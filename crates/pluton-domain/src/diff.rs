//! Las diferencias de un archivo, **ya tapadas**. Son contenido de un archivo: no se guardan en disco ni se imprimen.

/// Líneas que se entregan como mucho de un archivo.
pub const MAX_FILE_LINES: usize = 400;
/// Y de una respuesta entera: a partir de ahí los archivos salen como demasiado grandes.
pub const MAX_RESPONSE_LINES: usize = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Added,
    Removed,
    Context,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// Número en la versión anterior; `None` en lo añadido.
    pub old: Option<u32>,
    /// Número en la versión nueva; `None` en lo quitado.
    pub new: Option<u32>,
    /// Ya tapado y sin el signo inicial.
    pub text: String,
}

impl std::fmt::Debug for DiffLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DiffLine({:?}, {:?}, {:?})",
            self.kind, self.old, self.new
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    /// `@@ -a,b +c,d @@`, con la línea que da contexto solo si no lleva nada que tapar.
    pub header: String,
    pub lines: Vec<DiffLine>,
}

/// Por qué no se enseñan las diferencias de un archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoDiff {
    SecretsFile,
    Binary,
    TooLarge,
    /// GitHub no las manda, o mandan algo que no se entiende.
    NotSent,
    /// Se miran sin los espacios y no cambia nada más.
    OnlySpaces,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diff {
    Lines {
        hunks: Vec<DiffHunk>,
        truncated: bool,
    },
    Withheld(NoDiff),
}

impl Diff {
    #[must_use]
    pub fn lines(&self) -> usize {
        match self {
            Self::Lines { hunks, .. } => hunks.iter().map(|hunk| hunk.lines.len()).sum(),
            Self::Withheld(_) => 0,
        }
    }
}

/// Aplica el tope de una respuesta, en orden: lo que no cabe se queda fuera entero.
pub fn cap_response<'a>(diffs: impl IntoIterator<Item = &'a mut Diff>) {
    let mut used = 0;
    for diff in diffs {
        let lines = diff.lines();
        if used + lines > MAX_RESPONSE_LINES {
            *diff = Diff::Withheld(NoDiff::TooLarge);
            used = MAX_RESPONSE_LINES;
        } else {
            used += lines;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Diff, DiffHunk, DiffLine, DiffLineKind, NoDiff, cap_response};

    fn diff(lines: usize) -> Diff {
        let line = DiffLine {
            kind: DiffLineKind::Context,
            old: Some(1),
            new: Some(1),
            text: "qqq".to_owned(),
        };
        Diff::Lines {
            hunks: vec![DiffHunk {
                header: String::new(),
                lines: vec![line; lines],
            }],
            truncated: false,
        }
    }

    #[test]
    fn once_the_response_is_full_the_rest_is_too_large() {
        let mut all = [diff(2000), diff(900), diff(200), diff(1)];
        cap_response(&mut all);

        assert_eq!(all[0].lines(), 2000);
        assert_eq!(all[1].lines(), 900);
        assert_eq!(all[2], Diff::Withheld(NoDiff::TooLarge));
        assert_eq!(all[3], Diff::Withheld(NoDiff::TooLarge));
        assert!(!format!("{:?}", diff(1)).contains("qqq"));
    }
}
