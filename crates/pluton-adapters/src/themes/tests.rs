use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use pluton_domain::theme::{CustomTheme, TOKENS, ThemeDraft, ThemeProblem, check};

use super::{LocalThemes, ThemeWriteError, parse_theme};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "pluton-themes-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// Negro sobre blanco en todo lo que se lee: pasa las comprobaciones.
fn sample() -> CustomTheme {
    let colors = TOKENS
        .into_iter()
        .map(|token| {
            let ink = token.starts_with("text")
                || [
                    "accent",
                    "danger",
                    "warning",
                    "success",
                    "info",
                    "border-strong",
                ]
                .contains(&token);
            let value = if ink { "#000000" } else { "#ffffff" };
            (token.to_owned(), Some(value.to_owned()))
        })
        .collect();
    check(&ThemeDraft {
        name: Some("Ejemplo \"claro\"".to_owned()),
        base: Some("light".to_owned()),
        colors,
        unknown: Vec::new(),
    })
    .unwrap()
}

#[test]
fn what_is_exported_is_read_back_and_never_overwrites() {
    let folder = Folder::new();
    let themes = LocalThemes::new(Some(&folder.0));

    let first = themes.export(&sample()).unwrap();
    let second = themes.export(&sample()).unwrap();

    assert_eq!(
        (first.as_str(), second.as_str()),
        ("ejemplo-claro", "ejemplo-claro-2")
    );
    assert_eq!(themes.load(&first), Some(sample()));
    assert_eq!(themes.list().len(), 2);
}

#[test]
fn an_invalid_theme_is_not_written_and_says_why() {
    let folder = Folder::new();
    let themes = LocalThemes::new(Some(&folder.0));
    let text = sample().to_toml().replace("#000000", "#eeeeee");

    let refused = themes.import("malo.toml", &text);

    assert!(matches!(
        refused,
        Err(ThemeWriteError::Invalid(problems))
            if problems.iter().any(|p| matches!(p, ThemeProblem::Contrast { .. }))
    ));
    assert_eq!(themes.list().len(), 0);
}

#[test]
fn an_import_cannot_leave_the_folder_or_carry_anything_but_colours() {
    let folder = Folder::new();
    let themes = LocalThemes::new(Some(&folder.0));

    let id = themes
        .import("../../Fuera.toml", &sample().to_toml())
        .unwrap();

    assert_eq!(id, "fuera");
    assert!(folder.0.join("themes/fuera.toml").is_file());
    let css = format!("css = \"body {{}}\"\n{}", sample().to_toml());
    assert_eq!(
        parse_theme(&css),
        Err(vec![ThemeProblem::UnknownKey("css".to_owned())])
    );
    let url = sample()
        .to_toml()
        .replacen("\"#ffffff\"", "\"url(https://example.invalid/x)\"", 1);
    assert_eq!(
        parse_theme(&url),
        Err(vec![ThemeProblem::BadColor("surface")])
    );
}

#[test]
fn broken_large_and_badly_named_files_are_listed_with_their_problem() {
    let folder = Folder::new();
    let themes = LocalThemes::new(Some(&folder.0));
    let dir = folder.0.join("themes");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("roto.toml"), "name = \"x\"\nbase = ").unwrap();
    fs::write(dir.join("Con Espacios.toml"), sample().to_toml()).unwrap();
    fs::write(dir.join("enorme.toml"), "#".repeat(40_000)).unwrap();
    fs::write(dir.join("notas.txt"), "nada").unwrap();
    fs::create_dir(dir.join("carpeta.toml")).unwrap();

    let found: Vec<_> = themes
        .list()
        .into_iter()
        .map(|file| (file.id, file.theme.unwrap_err()))
        .collect();

    assert_eq!(
        found,
        [
            ("Con Espacios".to_owned(), vec![ThemeProblem::FileName]),
            ("carpeta".to_owned(), vec![ThemeProblem::Unreadable]),
            ("enorme".to_owned(), vec![ThemeProblem::TooLarge]),
            (
                "roto".to_owned(),
                vec![ThemeProblem::Syntax { line: Some(2) }]
            ),
        ]
    );
    assert_eq!(themes.load("../roto"), None);
}
