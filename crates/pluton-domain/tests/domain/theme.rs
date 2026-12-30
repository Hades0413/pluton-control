//! Temas propios: formato y contraste. Los de serie tienen que pasar las mismas reglas que se exigen.

use pluton_domain::theme::{
    CustomTheme, Rgb, TOKENS, ThemeDraft, ThemeProblem, check, is_theme_id, theme_id,
};

/// El tema de serie, leído de la hoja de estilos.
pub fn built_in(name: &str) -> ThemeDraft {
    let css = include_str!("../../../../ui/src/styles/tokens.css");
    let marker = format!(":root[data-theme='{name}'] {{");
    let Some((_, after)) = css.split_once(&marker) else {
        panic!("no hay tema {name}");
    };
    let block = after.split('}').next().unwrap_or_default();
    ThemeDraft {
        name: Some("Ejemplo".to_owned()),
        base: Some(if name == "light" { "light" } else { "dark" }.to_owned()),
        colors: block
            .lines()
            .filter_map(|line| line.trim().strip_prefix("--color-"))
            .filter_map(|line| line.trim_end_matches(';').split_once(": "))
            // Los carriles del grafo son de la interfaz: un tema propio usa los de su base.
            .filter(|(key, _)| !key.starts_with("lane-"))
            .map(|(key, value)| (key.to_owned(), Some(value.to_owned())))
            .collect(),
        unknown: Vec::new(),
    }
}

fn set(draft: &mut ThemeDraft, token: &str, value: &str) {
    let found = draft.colors.iter_mut().find(|(key, _)| key == token);
    let Some(found) = found else {
        panic!("no hay color {token}");
    };
    found.1 = Some(value.to_owned());
}

fn problems(draft: &ThemeDraft) -> Vec<ThemeProblem> {
    check(draft).err().unwrap_or_default()
}

#[test]
fn the_built_in_themes_have_every_token_and_pass_their_own_rules() {
    for name in ["hades", "light", "dark"] {
        let draft = built_in(name);
        assert_eq!(draft.colors.len(), TOKENS.len(), "{name}");
        let theme: CustomTheme = check(&draft).unwrap_or_else(|found| panic!("{name}: {found:?}"));
        assert_eq!(theme.colors().count(), TOKENS.len());
    }
}

#[test]
fn only_hex_colours_are_accepted() {
    for bad in [
        "red",
        "#fff",
        "#12345678",
        "#12345g",
        "url(x)",
        "#123456;}",
        "var(--a)",
        "",
    ] {
        assert_eq!(Rgb::parse(bad), None, "{bad}");
        let mut draft = built_in("hades");
        set(&mut draft, "text", bad);
        assert_eq!(problems(&draft), [ThemeProblem::BadColor("text")], "{bad}");
    }
    assert_eq!(Rgb::parse("#A0b1C2"), Some(Rgb(160, 177, 194)));
    assert_eq!(Rgb(160, 177, 194).hex(), "#a0b1c2");
}

#[test]
fn an_unreadable_pair_is_rejected_with_its_ratio() {
    let mut draft = built_in("hades");
    set(&mut draft, "text-muted", "#3a3f55");

    let found = problems(&draft);

    assert!(found.iter().any(|problem| matches!(
        problem,
        ThemeProblem::Contrast { foreground: "text-muted", background: "surface", ratio, required: 450 }
            if *ratio < 450
    )), "{found:?}");
}

#[test]
fn borders_and_the_accent_button_are_checked_too() {
    let mut draft = built_in("light");
    set(&mut draft, "border-strong", "#d6d8e0");
    set(&mut draft, "on-accent", "#8f4a00");
    let found = problems(&draft);
    let pairs: Vec<_> = found
        .iter()
        .filter_map(|problem| match problem {
            ThemeProblem::Contrast {
                foreground,
                background,
                required,
                ..
            } => Some((*foreground, *background, *required)),
            _ => None,
        })
        .collect();
    assert!(
        pairs.contains(&("border-strong", "surface", 300)),
        "{pairs:?}"
    );
    assert!(pairs.contains(&("on-accent", "accent", 450)), "{pairs:?}");
}

#[test]
fn missing_unknown_and_malformed_entries_are_all_listed() {
    let mut draft = built_in("dark");
    draft.colors.retain(|(key, _)| key != "nav");
    draft.colors.push(("font".to_owned(), Some("x".to_owned())));
    draft.unknown.push("css".to_owned());
    draft.name = Some("a\nb".to_owned());
    draft.base = Some("blue".to_owned());

    let found = problems(&draft);

    for expected in [
        ThemeProblem::MissingColor("nav"),
        ThemeProblem::UnknownKey("font".to_owned()),
        ThemeProblem::UnknownKey("css".to_owned()),
        ThemeProblem::BadName,
        ThemeProblem::BadBase,
    ] {
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
    }
}

#[test]
fn ids_are_file_names_and_never_paths() {
    for bad in ["", "../a", "a/b", "A", "a.toml", "a b", &"x".repeat(41)] {
        assert!(!is_theme_id(bad), "{bad:?}");
    }
    assert!(is_theme_id("mi-tema_2"));
    assert_eq!(theme_id("Mi Tema Añil!"), "mi-tema-anil");
    assert_eq!(theme_id("../.."), "tema");
    assert!(is_theme_id(&theme_id(&"á ".repeat(80))));
}
