//! Textos ajenos que se entregan como texto plano: sin secuencias de terminal ni controles y con un tope.

use crate::log::{is_direction_or_separator, sanitize};

/// Largo máximo, en bytes, de la ruta de un archivo de un repositorio.
pub const MAX_PATH: usize = 1024;

/// La ruta tal cual, o `None` si está vacía, es demasiado larga o lleva controles. No se limpia ni se recorta: una
/// ruta cambiada señalaría otro archivo.
#[must_use]
pub fn file_path(text: &str) -> Option<String> {
    let hostile = |c: char| c.is_control() || is_direction_or_separator(c);
    (!text.is_empty() && text.len() <= MAX_PATH && !text.chars().any(hostile))
        .then(|| text.to_owned())
}

/// Los primeros `max` caracteres ya limpios, y si se ha cortado algo.
#[must_use]
pub fn plain(text: &str, max: usize) -> (String, bool) {
    let mut clean = sanitize(text);
    let cut = clean.char_indices().nth(max).map(|(at, _)| at);
    if let Some(at) = cut {
        clean.truncate(at);
    }
    (clean, cut.is_some())
}

#[cfg(test)]
mod tests {
    use super::{MAX_PATH, file_path, plain};

    #[test]
    fn a_file_path_is_taken_whole_or_not_at_all() {
        let longest = "a".repeat(MAX_PATH);
        assert_eq!(file_path(&longest), Some(longest.clone()));
        assert_eq!(file_path("src/año.env"), Some("src/año.env".to_owned()));
        for bad in [
            "",
            "a\nb",
            "a\tb",
            "a\u{1b}[31m",
            "a\u{202e}b",
            &(longest + "a"),
        ] {
            assert_eq!(file_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn cuts_by_characters_and_removes_controls() {
        assert_eq!(plain("a\u{1b}[31mñ\u{202e}bc", 3), ("añb".to_owned(), true));
        assert_eq!(plain("añb", 3), ("añb".to_owned(), false));
        assert_eq!(plain("<b>x</b>", 20), ("<b>x</b>".to_owned(), false));
    }
}
