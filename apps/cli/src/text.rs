//! Texto seguro para la terminal y formatos comunes.

use std::fmt::Write;

use pluton_domain::config::{ConfigFile, ConfigProblem, ProblemKind};
use pluton_domain::log::{is_direction_or_separator, sanitize};

/// «labels.toml, línea 3: clave desconocida «exlude».»
#[must_use]
pub fn describe(problem: &ConfigProblem) -> String {
    let mut text = problem.file.name().to_owned();
    if let Some(line) = problem.line {
        // Escribir en un `String` no falla.
        write!(text, ", línea {line}").ok();
    }
    text.push_str(match problem.kind {
        ProblemKind::Unreadable => {
            ": no se puede leer (permisos, enlace roto, demasiado grande o no es un archivo de texto)"
        }
        ProblemKind::Disappeared => ": tenía exclusiones y ha desaparecido o está vacío",
        ProblemKind::Syntax => ": no es TOML válido",
        ProblemKind::UnknownKey => ": clave desconocida",
        ProblemKind::InvalidValue => ": valor no admitido",
    });
    if let Some(key) = &problem.key {
        write!(text, " en «{}»", clean(key)).ok();
    }
    text.push_str(match problem.file {
        ConfigFile::Preferences => ". Se usa el valor por defecto.",
        ConfigFile::Labels => ". No se consulta ni se muestra nada hasta corregirlo.",
    });
    text
}

/// Texto de una sola línea: sin secuencias de escape ni controles ([`sanitize`]), y con los saltos de línea y
/// tabuladores convertidos en un espacio para que un título no pueda inventar líneas.
pub(crate) fn clean(text: &str) -> String {
    sanitize(text).replace(['\n', '\t'], " ")
}

/// `serde_json` ya escapa los controles C0; DEL, C1 y los bidireccionales se escapan aquí, sin perder el dato.
pub(crate) fn escape_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_control() || is_direction_or_separator(c) {
            // Todos están en el plano básico: cuatro cifras bastan.
            // Escribir en un `String` no falla.
            write!(out, "\\u{:04x}", u32::from(c)).ok();
        } else {
            out.push(c);
        }
    }
    out
}

/// «hace 5 min».
pub(crate) fn age(now: i64, at: Option<i64>) -> String {
    match at {
        Some(at) => format!("hace {}", span(now.saturating_sub(at))),
        None => "sin datos".to_owned(),
    }
}

/// Duración en la mayor unidad útil.
pub(crate) fn span(secs: i64) -> String {
    let secs = secs.max(0);
    if secs < 60 {
        format!("{secs} s")
    } else if secs < 3600 {
        format!("{} min", secs / 60)
    } else if secs < 86_400 {
        format!("{} h", secs / 3600)
    } else {
        format!("{} d", secs / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::{age, clean, escape_json, span};

    #[test]
    fn removes_escape_sequences_and_control_characters() {
        for (dirty, expected) in [
            ("\u{1b}[31mred\u{1b}[0m", "red"),
            ("a\u{1b}]0;title\u{7}b", "ab"),
            (
                "a\u{1b}]8;;https://evil.example\u{1b}\\link\u{1b}]8;;\u{1b}\\b",
                "alinkb",
            ),
            ("a\u{9b}2Jb", "ab"),
            ("a\u{9d}0;x\u{9c}b", "ab"),
            ("a\r\u{8}\u{7f}\u{0}b", "ab"),
            ("one\ntwo\tthree", "one two three"),
            ("abc\u{202e}fdp.exe\u{2066}x\u{2069}\u{200f}", "abcfdp.exex"),
            ("a\u{2028}b\u{061c}c", "abc"),
            ("acción ✓ 中", "acción ✓ 中"),
            ("cut\u{1b}", "cut"),
            ("cut\u{1b}[12", "cut"),
        ] {
            assert_eq!(clean(dirty), expected, "{dirty:?}");
        }
    }

    #[test]
    fn json_keeps_the_data_but_never_writes_raw_controls() {
        let value = "a\u{1b}\u{7f}\u{9b}\u{202e}b";
        let json = escape_json(&serde_json::to_string(value).unwrap());

        assert!(
            json.chars().all(|c| !c.is_control() && c != '\u{202e}'),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<String>(&json).unwrap(), value);
    }

    #[test]
    fn ages_use_the_largest_useful_unit() {
        assert_eq!(age(100, None), "sin datos");
        assert_eq!(age(100, Some(95)), "hace 5 s");
        assert_eq!(span(-3), "0 s");
        assert_eq!(span(120), "2 min");
        assert_eq!(span(7200), "2 h");
        assert_eq!(span(200_000), "2 d");
    }
}
