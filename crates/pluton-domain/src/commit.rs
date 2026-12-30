//! El detalle de un commit, pedido bajo demanda. No se guarda. Los textos llegan ya tapados.

use crate::detail::ChangedFile;
use crate::time::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDetail {
    pub sha: String,
    /// Primera línea del mensaje.
    pub title: String,
    pub body: String,
    pub body_truncated: bool,
    pub author: Option<String>,
    pub committed_at: Option<Timestamp>,
    pub additions: u32,
    pub deletions: u32,
    pub files: Vec<ChangedFile>,
    pub more_files: bool,
    /// Si la firma es válida; `None` si GitHub no lo dice.
    pub verified: Option<bool>,
    pub parents: Vec<String>,
}

/// Un identificador de commit de Git, completo.
#[must_use]
pub fn is_commit_sha(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}
