//! Registro de un paso de CI. Se entrega y se olvida: nunca se guarda.
//!
//! El texto de GitHub es ajeno: antes de llegar a una vista pasa por [`sanitize`].

/// Lo que se entrega de un registro: como mucho su final.
#[derive(Clone, PartialEq, Eq)]
pub struct LogTail {
    pub text: String,
    /// Se descartó el principio para no pasar del tope.
    pub truncated: bool,
}

/// El contenido de un registro puede ser sensible: no se imprime al depurar.
impl std::fmt::Debug for LogTail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogTail")
            .field("truncated", &self.truncated)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepLog {
    Available {
        log: LogTail,
        /// No había registro del paso: es el del trabajo entero.
        whole_job: bool,
    },
    /// El paso o el trabajo siguen en marcha: GitHub lo ofrecerá al terminar.
    NotYet,
    NoPermission,
    /// GitHub no lo ofrece: queda «Ver en GitHub».
    Unavailable,
}

/// Caracteres que cambian el orden o la forma de lo que se ve sin ser de control.
#[must_use]
pub fn is_direction_or_separator(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Quita secuencias de escape ANSI, caracteres de control y controles bidireccionales. Conserva los saltos de línea y
/// los tabuladores. Una secuencia sin terminar no se lleva las líneas siguientes.
#[must_use]
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next_if(|&next| next != '\n') {
                Some('[') => skip_control_sequence(&mut chars),
                // Cadenas (título de ventana, enlaces…): hasta BEL o el terminador.
                Some(']' | 'P' | 'X' | '^' | '_') => skip_string(&mut chars),
                _ => {}
            },
            '\u{9b}' => skip_control_sequence(&mut chars),
            '\u{90}' | '\u{9d}'..='\u{9f}' | '\u{98}' => skip_string(&mut chars),
            '\n' | '\t' => out.push(c),
            // La marca de orden de bytes con la que empiezan los registros.
            '\u{feff}' => {}
            c if c.is_control() || is_direction_or_separator(c) => {}
            c => out.push(c),
        }
    }
    out
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn skip_control_sequence(chars: &mut Chars<'_>) {
    while let Some(c) = chars.next_if(|&c| c != '\n') {
        if ('\u{40}'..='\u{7e}').contains(&c) {
            break;
        }
    }
}

fn skip_string(chars: &mut Chars<'_>) {
    while let Some(c) = chars.next_if(|&c| c != '\n') {
        match c {
            '\u{7}' | '\u{9c}' => break,
            '\u{1b}' => {
                chars.next_if(|&c| c != '\n');
                break;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LogTail, sanitize};

    #[test]
    fn keeps_the_lines_and_removes_the_colours() {
        let log = "\u{feff}\u{1b}[36;1mcargo test\u{1b}[0m\r\n\tok\u{202e}\u{8}\n";

        assert_eq!(sanitize(log), "cargo test\n\tok\n");
    }

    #[test]
    fn an_unfinished_sequence_does_not_eat_the_next_lines() {
        for broken in ["\u{1b}]0;title", "\u{1b}[12", "\u{1b}", "\u{9d}x\u{1b}"] {
            assert_eq!(sanitize(&format!("a{broken}\nb")), "a\nb", "{broken:?}");
        }
    }

    #[test]
    fn debugging_does_not_print_the_log() {
        let log = LogTail {
            text: "log-SENTINEL".to_owned(),
            truncated: true,
        };

        assert!(!format!("{log:?}").contains("SENTINEL"));
    }
}
