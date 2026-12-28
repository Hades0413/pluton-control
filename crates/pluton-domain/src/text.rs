//! Textos ajenos que se entregan como texto plano: sin secuencias de terminal ni controles y con un tope.

use crate::log::sanitize;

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
    use super::plain;

    #[test]
    fn cuts_by_characters_and_removes_controls() {
        assert_eq!(plain("a\u{1b}[31mñ\u{202e}bc", 3), ("añb".to_owned(), true));
        assert_eq!(plain("añb", 3), ("añb".to_owned(), false));
        assert_eq!(plain("<b>x</b>", 20), ("<b>x</b>".to_owned(), false));
    }
}
