//! La configuración local (XDG): `config.toml` para las preferencias y `labels.toml` para etiquetas y exclusiones.
//! La leen con este mismo adaptador la app de escritorio y la CLI.
//!
//! `config.toml` es tolerante: un valor inválido se avisa y se usa el de por defecto. `labels.toml` falla cerrado:
//! si no se puede usar entero, no hay reglas y nada se consulta ni se enseña.

mod edit;
mod interface;
mod labels;
mod preferences;

pub use edit::{EditRefused, LabelsEdit};

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::SystemTime;

use pluton_application::Context;
use pluton_application::ports::{ConfigError, ConfigRepository};
use pluton_domain::config::{ConfigFile, ConfigProblem, ProblemKind};
use pluton_domain::labels::LabelRules;
use pluton_domain::preferences::{PreferenceChange, Preferences};

/// Ningún archivo de configuración legítimo se acerca.
const MAX_FILE: u64 = 256 * 1024;

/// Directorio de la aplicación. `config_home` es `XDG_CONFIG_HOME`; si falta o no es absoluto se usa `~/.config`.
#[must_use]
pub fn config_dir(config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match config_home.filter(|path| path.is_absolute()) {
        Some(path) => path.to_owned(),
        None => home.filter(|path| path.is_absolute())?.join(".config"),
    };
    Some(base.join("pluton-control"))
}

/// Por qué no se ha guardado un cambio.
#[derive(Debug, thiserror::Error)]
pub enum ConfigWriteError {
    #[error("there is no configuration directory")]
    NoDirectory,
    #[error("the value is not allowed")]
    InvalidValue,
    /// El archivo actual no se entiende: reescribirlo perdería lo que tiene.
    #[error("the current file cannot be edited safely")]
    Unsafe,
    #[error("the file could not be written: {0}")]
    Io(#[from] io::Error),
    /// `labels.toml` no se puede usar entero: no se escribe encima.
    #[error("the labels file cannot be understood")]
    Broken,
    #[error("it is covered by an entry for the whole owner")]
    CoveredByOwner,
}

/// Preferencias ya interpretadas y lo que hubo que ignorar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadedPreferences {
    pub preferences: Preferences,
    pub problems: Vec<ConfigProblem>,
}

/// Los dos archivos de un directorio de configuración. Las copias comparten lo que se ha visto.
#[derive(Debug, Clone, Default)]
pub struct LocalConfig {
    dir: Option<PathBuf>,
    /// Ya se han leído exclusiones: que el archivo falte o se vacíe después no las puede quitar en silencio.
    seen_exclusions: Arc<AtomicBool>,
}

impl LocalConfig {
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            seen_exclusions: Arc::default(),
        }
    }

    #[must_use]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    fn path(&self, file: ConfigFile) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(file.name()))
    }

    /// Las reglas vigentes, leídas ahora: un cambio en el archivo vale desde la siguiente operación.
    ///
    /// # Errors
    ///
    /// Si `labels.toml` no se puede usar entero.
    pub fn load_labels(&self) -> Result<LabelRules, ConfigProblem> {
        let Some(path) = self.path(ConfigFile::Labels) else {
            return Ok(LabelRules::default());
        };
        let problem = |kind| ConfigProblem {
            file: ConfigFile::Labels,
            kind,
            line: None,
            key: None,
        };
        let text = read(&path).map_err(|()| problem(ProblemKind::Unreadable))?;
        let gone = text.as_ref().is_none_or(String::is_empty);
        if gone && self.seen_exclusions.load(Ordering::Relaxed) {
            return Err(problem(ProblemKind::Disappeared));
        }
        let rules = labels::parse(text.as_deref().unwrap_or_default())?;
        self.seen_exclusions
            .store(!rules.excluded.is_empty(), Ordering::Relaxed);
        Ok(rules)
    }

    /// Nunca falla: lo que no se entiende se avisa y vale el valor por defecto.
    #[must_use]
    pub fn load_preferences(&self) -> LoadedPreferences {
        let Some(path) = self.path(ConfigFile::Preferences) else {
            return LoadedPreferences::default();
        };
        match read(&path) {
            Ok(text) => preferences::parse(text.as_deref().unwrap_or_default()),
            Err(()) => LoadedPreferences {
                preferences: Preferences::default(),
                problems: vec![ConfigProblem {
                    file: ConfigFile::Preferences,
                    kind: ProblemKind::Unreadable,
                    line: None,
                    key: None,
                }],
            },
        }
    }

    /// Cambia solo esa clave; los comentarios y lo desconocido se quedan.
    ///
    /// # Errors
    ///
    /// Si el valor no vale, el archivo no se puede editar sin perder nada o no se puede escribir.
    pub fn save_preference(&self, change: &PreferenceChange) -> Result<(), ConfigWriteError> {
        if !change.is_valid() {
            return Err(ConfigWriteError::InvalidValue);
        }
        self.rewrite(|text| preferences::apply(text, std::slice::from_ref(change)))
    }

    /// Todo lo conocido vuelve a su valor por defecto.
    ///
    /// # Errors
    ///
    /// Como [`Self::save_preference`].
    pub fn reset_preferences(&self) -> Result<(), ConfigWriteError> {
        self.rewrite(preferences::reset)
    }

    /// Excluye, vuelve a incluir o etiqueta en `labels.toml`. Devuelve si ha cambiado algo.
    ///
    /// # Errors
    ///
    /// Si el archivo actual no se entiende, lo pedido lo cubre una entrada del propietario o no se puede escribir.
    pub fn edit_labels(&self, change: &LabelsEdit) -> Result<bool, ConfigWriteError> {
        let dir = self.dir.as_deref().ok_or(ConfigWriteError::NoDirectory)?;
        create_dir(dir)?;
        let lock = File::open(dir)?;
        lock.lock()?;
        let rules = self.load_labels().map_err(|_| ConfigWriteError::Broken)?;
        let path = dir.join(ConfigFile::Labels.name());
        // Con un enlace (dotfiles) se escribe su destino, no se sustituye el enlace.
        let target = match path.symlink_metadata() {
            Ok(found) if found.is_symlink() => fs::canonicalize(&path)?,
            _ => path,
        };
        let current = read(&target).map_err(|()| ConfigWriteError::Broken)?;
        let text = current.as_deref().unwrap_or(labels::TEMPLATE);
        let edited = edit::apply(text, &rules, change).map_err(|refused| match refused {
            EditRefused::CoveredByOwner => ConfigWriteError::CoveredByOwner,
            EditRefused::Unsafe => ConfigWriteError::Unsafe,
        })?;
        let Some(edited) = edited else {
            return Ok(false);
        };
        let after = labels::parse(&edited).map_err(|_| ConfigWriteError::Unsafe)?;
        if !edit::is_as_asked(&rules, &after, change) || edited.len() as u64 > MAX_FILE {
            return Err(ConfigWriteError::Unsafe);
        }
        replace(&target, &edited)?;
        restrict(&target)?;
        self.seen_exclusions
            .store(!after.excluded.is_empty(), Ordering::Relaxed);
        Ok(true)
    }

    fn rewrite(
        &self,
        edit: impl FnOnce(&str) -> Result<String, ConfigWriteError>,
    ) -> Result<(), ConfigWriteError> {
        let dir = self.dir.as_deref().ok_or(ConfigWriteError::NoDirectory)?;
        create_dir(dir)?;
        // El cerrojo va sobre el directorio: no deja archivos y vale entre procesos.
        let lock = File::open(dir)?;
        lock.lock()?;
        let path = dir.join(ConfigFile::Preferences.name());
        // Con un enlace (dotfiles) se escribe su destino, no se sustituye el enlace.
        let target = match path.symlink_metadata() {
            Ok(found) if found.is_symlink() => fs::canonicalize(&path)?,
            _ => path,
        };
        let text = read(&target).map_err(|()| ConfigWriteError::Unsafe)?;
        let edited = edit(text.as_deref().unwrap_or(preferences::TEMPLATE))?;
        replace(&target, &edited)?;
        Ok(())
    }

    /// Crea comentados los archivos que falten; nunca toca el contenido de los que hay. `labels.toml` queda solo para
    /// su dueño.
    ///
    /// # Errors
    ///
    /// Si no se puede escribir en el directorio.
    pub fn create_missing(&self) -> io::Result<()> {
        let Some(dir) = self.dir.as_deref() else {
            return Ok(());
        };
        create_dir(dir)?;
        create_new(
            &dir.join(ConfigFile::Preferences.name()),
            preferences::TEMPLATE,
        )?;
        let labels = dir.join(ConfigFile::Labels.name());
        // Sin plantilla si ya se habían leído exclusiones: taparía que el archivo ha desaparecido.
        if !self.seen_exclusions.load(Ordering::Relaxed) {
            create_new(&labels, labels::TEMPLATE)?;
        }
        restrict(&labels)
    }

    /// Cambia cuando cambia alguno de los dos archivos; sirve para no releer sin motivo.
    #[must_use]
    pub fn stamp(&self) -> [Option<(SystemTime, u64)>; 2] {
        [ConfigFile::Preferences, ConfigFile::Labels].map(|file| {
            let found = fs::metadata(self.path(file)?).ok()?;
            Some((found.modified().ok()?, found.len()))
        })
    }
}

impl ConfigRepository for LocalConfig {
    fn label_rules(
        &self,
        _ctx: &Context,
    ) -> impl Future<Output = Result<LabelRules, ConfigError>> + Send {
        // Una lectura local y pequeña. El detalle lo da `load_labels` a quien lo tenga que enseñar.
        std::future::ready(self.load_labels().map_err(|_| ConfigError))
    }

    fn preferences(
        &self,
        _ctx: &Context,
    ) -> impl Future<Output = Result<Preferences, ConfigError>> + Send {
        std::future::ready(Ok(self.load_preferences().preferences))
    }
}

/// `None` si no existe. Un enlace roto, algo que no sea un archivo o uno enorme son un error.
fn read(path: &Path) -> Result<Option<String>, ()> {
    match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
        Ok(_) => {}
    }
    // Antes de abrir: una tubería con nombre bloquearía.
    if !fs::metadata(path).map_err(|_| ())?.is_file() {
        return Err(());
    }
    let mut text = String::new();
    File::open(path)
        .map_err(|_| ())?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|_| ())?;
    if text.len() as u64 > MAX_FILE {
        return Err(());
    }
    Ok(Some(text))
}

pub(crate) fn create_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Un temporal completo y ya en disco junto al destino.
fn temporary(target: &Path, text: &str) -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let path = target.with_file_name(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    if let Err(error) = written {
        fs::remove_file(&path).ok();
        return Err(error);
    }
    Ok(path)
}

/// Sustituye de una vez, conservando los permisos que tuviera.
pub(crate) fn replace(target: &Path, text: &str) -> io::Result<()> {
    let temporary = temporary(target, text)?;
    let moved = match fs::metadata(target) {
        Ok(found) => fs::set_permissions(&temporary, found.permissions()),
        Err(_) => Ok(()),
    }
    .and_then(|()| fs::rename(&temporary, target));
    if moved.is_err() {
        fs::remove_file(&temporary).ok();
    }
    moved
}

/// Aparece entero o no aparece, y nunca sobre algo que ya exista.
fn create_new(target: &Path, text: &str) -> io::Result<()> {
    if target.symlink_metadata().is_ok() {
        return Ok(());
    }
    let temporary = temporary(target, text)?;
    let linked = fs::hard_link(&temporary, target);
    fs::remove_file(&temporary).ok();
    match linked {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    }
}

/// Deja un archivo normal solo para su dueño. A través de un enlace no se cambia nada.
pub(crate) fn restrict(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(found) = path.symlink_metadata()
            && found.is_file()
            && found.permissions().mode() & 0o077 != 0
        {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(())
}

/// La línea (desde 1) en la que cae una posición.
fn line_of(text: &str, offset: usize) -> u32 {
    let before = text.bytes().take(offset).filter(|&byte| byte == b'\n');
    u32::try_from(before.count() + 1).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
