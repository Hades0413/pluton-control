//! Los temas propios: un archivo TOML por tema en `themes/`, junto a la configuración. Se lee con tope de tamaño, no se
//! sigue ninguna referencia a fuera y nunca se escribe encima de un archivo que ya exista.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pluton_domain::theme::{
    CustomTheme, MAX_THEME_FILE, MAX_THEMES, ThemeDraft, ThemeProblem, check, is_theme_id, theme_id,
};
use toml_edit::{Document, Item};

use crate::config::create_dir;

const EXTENSION: &str = ".toml";

/// Un archivo de la carpeta: su identificador y el tema, o por qué no vale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeFile {
    pub id: String,
    pub theme: Result<CustomTheme, Vec<ThemeProblem>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ThemeWriteError {
    #[error("the theme is not valid")]
    Invalid(Vec<ThemeProblem>),
    #[error("there is no configuration directory")]
    NoDirectory,
    #[error("the theme could not be written: {0}")]
    Io(#[from] io::Error),
}

/// Lo que dice un archivo, ya como texto. La comprobación es del dominio.
///
/// # Errors
///
/// Si es demasiado grande, no es TOML o el tema no cumple.
pub fn parse_theme(text: &str) -> Result<CustomTheme, Vec<ThemeProblem>> {
    if text.len() > MAX_THEME_FILE {
        return Err(vec![ThemeProblem::TooLarge]);
    }
    let document = Document::parse(text).map_err(|error| {
        let line = error.span().map(|span| {
            let before = text.bytes().take(span.start).filter(|&byte| byte == b'\n');
            u32::try_from(before.count() + 1).unwrap_or(u32::MAX)
        });
        vec![ThemeProblem::Syntax { line }]
    })?;
    let mut draft = ThemeDraft::default();
    let string = |item: &Item| item.as_str().map(str::to_owned);
    for (key, item) in document.as_table() {
        match key {
            "name" => draft.name = string(item),
            "base" => draft.base = string(item),
            "colors" => match item.as_table_like() {
                Some(table) => {
                    draft.colors = table
                        .iter()
                        .map(|(key, value)| (key.to_owned(), string(value)))
                        .collect();
                }
                None => draft.unknown.push(key.to_owned()),
            },
            _ => draft.unknown.push(key.to_owned()),
        }
    }
    check(&draft)
}

#[derive(Debug, Clone, Default)]
pub struct LocalThemes {
    dir: Option<PathBuf>,
}

impl LocalThemes {
    /// `config_dir` es la carpeta de la aplicación, la de `config.toml`.
    #[must_use]
    pub fn new(config_dir: Option<&Path>) -> Self {
        Self {
            dir: config_dir.map(|dir| dir.join("themes")),
        }
    }

    #[must_use]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Los archivos `.toml` de la carpeta, por nombre y con un máximo.
    fn files(&self) -> Vec<(String, PathBuf)> {
        let Some(entries) = self.dir.as_deref().and_then(|dir| fs::read_dir(dir).ok()) else {
            return Vec::new();
        };
        let mut found: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let stem = name.strip_suffix(EXTENSION)?;
                (!stem.is_empty() && !stem.starts_with('.'))
                    .then(|| (stem.to_owned(), entry.path()))
            })
            .collect();
        found.sort();
        found.truncate(MAX_THEMES);
        found
    }

    #[must_use]
    pub fn list(&self) -> Vec<ThemeFile> {
        self.files()
            .into_iter()
            .map(|(id, path)| {
                let theme = if is_theme_id(&id) {
                    read(&path)
                } else {
                    Err(vec![ThemeProblem::FileName])
                };
                ThemeFile { id, theme }
            })
            .collect()
    }

    /// El tema con ese identificador, si está y vale.
    #[must_use]
    pub fn load(&self, id: &str) -> Option<CustomTheme> {
        let dir = self.dir.as_deref().filter(|_| is_theme_id(id))?;
        read(&dir.join(format!("{id}{EXTENSION}"))).ok()
    }

    /// Cambia si se toca algún archivo de la carpeta.
    #[must_use]
    pub fn stamp(&self) -> Vec<(String, Option<SystemTime>, u64)> {
        self.files()
            .into_iter()
            .map(|(id, path)| {
                let found = fs::metadata(path).ok();
                let modified = found.as_ref().and_then(|found| found.modified().ok());
                (id, modified, found.map_or(0, |found| found.len()))
            })
            .collect()
    }

    /// Comprueba el texto y, solo si vale, lo guarda tal cual en un archivo nuevo. `file_name` es el que tenía.
    ///
    /// # Errors
    ///
    /// Si no es un tema válido o no se puede escribir.
    pub fn import(&self, file_name: &str, text: &str) -> Result<String, ThemeWriteError> {
        parse_theme(text).map_err(ThemeWriteError::Invalid)?;
        let stem = file_name.strip_suffix(EXTENSION).unwrap_or(file_name);
        self.create(&theme_id(stem), text)
    }

    /// Guarda un tema como punto de partida para editarlo.
    ///
    /// # Errors
    ///
    /// Si no se puede escribir.
    pub fn export(&self, theme: &CustomTheme) -> Result<String, ThemeWriteError> {
        self.create(&theme_id(&theme.name), &theme.to_toml())
    }

    /// El primer nombre libre: `id`, `id-2`, `id-3`…
    fn create(&self, id: &str, text: &str) -> Result<String, ThemeWriteError> {
        let dir = self.dir.as_deref().ok_or(ThemeWriteError::NoDirectory)?;
        create_dir(dir)?;
        if self.files().len() >= MAX_THEMES {
            return Err(io::Error::from(io::ErrorKind::QuotaExceeded).into());
        }
        for number in 1..=MAX_THEMES + 1 {
            let candidate = if number == 1 {
                id.to_owned()
            } else {
                format!("{id}-{number}")
            };
            if !is_theme_id(&candidate) {
                break;
            }
            let path = dir.join(format!("{candidate}{EXTENSION}"));
            let opened = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path);
            match opened {
                Ok(mut file) => {
                    let written = file
                        .write_all(text.as_bytes())
                        .and_then(|()| file.sync_all());
                    if let Err(error) = written {
                        fs::remove_file(&path).ok();
                        return Err(error.into());
                    }
                    return Ok(candidate);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
        }
        Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
    }
}

/// Solo archivos normales (o enlaces a ellos, como en unos dotfiles) y de tamaño razonable.
fn read(path: &Path) -> Result<CustomTheme, Vec<ThemeProblem>> {
    let unreadable = |_| vec![ThemeProblem::Unreadable];
    let found = fs::metadata(path).map_err(unreadable)?;
    if !found.is_file() {
        return Err(vec![ThemeProblem::Unreadable]);
    }
    let limit = MAX_THEME_FILE as u64 + 1;
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit).read_to_string(&mut text))
        .map_err(unreadable)?;
    parse_theme(&text)
}

#[cfg(test)]
#[path = "themes/tests.rs"]
mod tests;
