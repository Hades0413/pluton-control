//! El detalle de un elemento, pedido bajo demanda. No se guarda.
//!
//! Los textos son de terceros: llegan ya limpios y recortados ([`crate::text::plain`]) y se muestran como texto. Ningún
//! tipo tiene un campo para el valor de un secreto ni para el contenido sin tapar de un archivo: del archivo donde está
//! un secreto solo existe un fragmento ([`CodeSnippet`]) que el adaptador entrega ya tapado.

use crate::alert::{AlertState, Severity};
use crate::diff::Diff;
use crate::link::GitHubUrl;
use crate::time::Timestamp;

/// Topes, en caracteres, de los textos de terceros.
pub const MAX_TITLE: usize = 500;
pub const MAX_DESCRIPTION: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyScope {
    Runtime,
    Development,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relationship {
    Direct,
    Transitive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismissedReason {
    FixStarted,
    Inaccurate,
    NoBandwidth,
    NotUsed,
    TolerableRisk,
    Other,
}

/// Aviso de Dependabot completo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyAlertDetail {
    pub number: u32,
    pub state: AlertState,
    pub severity: Severity,
    pub package: String,
    pub ecosystem: String,
    pub manifest_path: String,
    pub scope: Option<DependencyScope>,
    pub relationship: Option<Relationship>,
    pub vulnerable_range: Option<String>,
    /// `None` si aún no hay versión que lo arregle.
    pub patched_version: Option<String>,
    pub cve_id: Option<String>,
    pub ghsa_id: Option<String>,
    /// Puntuación CVSS en décimas (0 a 100).
    pub cvss_tenths: Option<u8>,
    pub cvss_vector: Option<String>,
    pub summary: String,
    pub description: String,
    pub description_truncated: bool,
    pub published_at: Option<Timestamp>,
    /// Última revisión del aviso de seguridad.
    pub updated_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub fixed_at: Option<Timestamp>,
    pub dismissed_at: Option<Timestamp>,
    pub dismissed_reason: Option<DismissedReason>,
    pub url: GitHubUrl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    FalsePositive,
    WontFix,
    Revoked,
    UsedInTests,
    PatternEdited,
    PatternDeleted,
    HiddenByConfig,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Validity {
    Active,
    Inactive,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationKind {
    Commit,
    WikiCommit,
    Issue,
    Discussion,
    PullRequest,
    ActionsLog,
    Other,
}

/// Dónde está un secreto: solo la posición.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretLocation {
    pub kind: LocationKind,
    pub path: Option<String>,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub commit: Option<String>,
    pub url: Option<GitHubUrl>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretAlertDetail {
    pub number: u32,
    pub secret_type: String,
    pub state: AlertState,
    pub resolution: Option<Resolution>,
    /// `None` si GitHub no la da.
    pub validity: Option<Validity>,
    pub publicly_leaked: Option<bool>,
    /// Empresa que emitió la credencial.
    pub provider: Option<String>,
    /// Se subió saltándose la protección de envío.
    pub push_protection_bypassed: Option<bool>,
    pub push_protection_bypassed_at: Option<Timestamp>,
    /// Está en más de un repositorio.
    pub multi_repo: Option<bool>,
    pub created_at: Timestamp,
    pub updated_at: Option<Timestamp>,
    pub resolved_at: Option<Timestamp>,
    pub locations: Vec<SecretLocation>,
    /// Hay más ubicaciones que las entregadas.
    pub more_locations: bool,
    pub url: GitHubUrl,
}

/// Una línea del fragmento, **ya tapada**.
#[derive(Clone, PartialEq, Eq)]
pub struct CodeLine {
    /// Desde 1, como en el archivo.
    pub number: u32,
    pub text: String,
    /// GitHub señala aquí el secreto.
    pub flagged: bool,
}

/// Aunque va tapado, es contenido de un archivo: no se imprime al depurar.
impl std::fmt::Debug for CodeLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeLine")
            .field("number", &self.number)
            .field("flagged", &self.flagged)
            .finish_non_exhaustive()
    }
}

/// Por qué no hay código que enseñar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCode {
    /// Está en una incidencia, un PR, la wiki o un registro, no en un archivo de un commit.
    NotACommit,
    /// Binario o no es UTF-8.
    Binary,
    TooLarge,
    /// El token no tiene `Contents` de lectura.
    NoPermission,
    /// GitHub ya no tiene esa versión del archivo.
    Gone,
    /// La ubicación no encaja con el archivo.
    Mismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSnippet {
    pub path: String,
    pub commit: String,
    /// Primera línea del mensaje del commit, **ya tapada**.
    pub title: Option<String>,
    pub author: Option<String>,
    /// `None` si GitHub no la da.
    pub committed_at: Option<Timestamp>,
    pub lines: Vec<CodeLine>,
    /// Se puede pedir un tramo más amplio.
    pub more_lines: bool,
}

/// El código de una ubicación de un secreto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretCode {
    Shown(CodeSnippet),
    Withheld(NoCode),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullState {
    Open,
    Closed,
    Merged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Removed,
    Modified,
    Renamed,
    Copied,
    Changed,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub previous_path: Option<String>,
    pub status: FileStatus,
    pub additions: u32,
    pub deletions: u32,
    /// Ya tapadas.
    pub diff: Diff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mergeable {
    Yes,
    No,
    /// GitHub aún lo está calculando.
    Unknown,
}

/// `mergeable_state` de GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeState {
    Clean,
    Dirty,
    Blocked,
    Behind,
    Unstable,
    Draft,
    HasHooks,
    Unknown,
}

impl Mergeable {
    /// El campo `mergeable` de GitHub, nulo mientras lo calcula.
    #[must_use]
    pub fn from_github(value: Option<bool>) -> Self {
        match value {
            Some(true) => Self::Yes,
            Some(false) => Self::No,
            None => Self::Unknown,
        }
    }
}

impl MergeState {
    /// Un valor que no se conoce es «no se sabe», que nunca permite fusionar.
    #[must_use]
    pub fn from_github(value: Option<&str>) -> Self {
        match value {
            Some("clean") => Self::Clean,
            Some("dirty") => Self::Dirty,
            Some("blocked") => Self::Blocked,
            Some("behind") => Self::Behind,
            Some("unstable") => Self::Unstable,
            Some("draft") => Self::Draft,
            Some("has_hooks") => Self::HasHooks,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestDetail {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub state: PullState,
    pub draft: bool,
    pub base_branch: String,
    pub head_branch: String,
    pub head_sha: String,
    pub description: String,
    pub description_truncated: bool,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub files: Vec<ChangedFile>,
    pub more_files: bool,
    pub mergeable: Mergeable,
    pub merge_state: MergeState,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub url: GitHubUrl,
}
