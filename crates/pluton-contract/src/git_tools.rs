//! «Git local», lo avanzado: recolocar a mano, arreglar conflictos por trozos, comparar, deshacer y recuperar.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::detail::ChangedFileDto;

/// Lo último que hizo la aplicación en un repositorio y se puede deshacer (o rehacer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitUndo")]
pub struct GitUndoDto {
    /// Se devuelve tal cual al pulsar: si ya no es lo último, responde `Changed`.
    pub token: String,
    pub step: GitStepDto,
    /// La rama o el commit de que se trata, para decirlo.
    pub subject: String,
    /// Lo que se cambiaría ya está en el remoto: hay que confirmarlo.
    pub pushed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitStep")]
pub enum GitStepDto {
    Commit,
    Amend,
    UndoCommit,
    SwitchBranch,
    CreateBranch,
    RenameBranch,
    DeleteBranch,
    Merge,
    Rebase,
    CherryPick,
    Revert,
    Reset,
    Pull,
}

/// Otra carpeta de trabajo del mismo repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitWorktree")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "son hechos independientes, no estados que se excluyan"
)]
pub struct GitWorktreeDto {
    /// Opaco; solo vale para este repositorio.
    pub id: String,
    pub name: String,
    /// Con `~` en lugar de la carpeta personal.
    pub folder: String,
    pub branch: Option<String>,
    /// La que está abierta ahora.
    pub current: bool,
    /// La principal: no se puede quitar.
    pub main: bool,
    pub locked: bool,
    /// La carpeta ya no está.
    pub missing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RebaseChoice")]
pub enum RebaseChoiceDto {
    Pick,
    /// Con otro mensaje.
    Reword,
    /// Se une al anterior y se juntan los mensajes (o vale `message`).
    Squash,
    /// Se une al anterior y su mensaje se descarta.
    Fixup,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "RebaseStep")]
pub struct RebaseStepDto {
    pub sha: String,
    pub choice: RebaseChoiceDto,
    /// Obligatorio en `reword`; opcional en `squash`; en los demás, `null`.
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RebaseCommit")]
pub struct RebaseCommitDto {
    pub sha: String,
    /// Entero, para corregirlo.
    pub message: String,
    pub author: String,
    #[ts(type = "number")]
    pub date: i64,
    pub pushed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RebaseBlock")]
pub enum RebaseBlockDto {
    /// Hay mezclas entre medias: se perderían.
    Merges,
    /// Más de los que se pueden ordenar a mano.
    TooMany,
    /// Ese commit no está por debajo de la rama actual.
    NotBelow,
    /// No hay ningún commit por encima.
    Nothing,
    /// Algo a medias o cambios sin guardar.
    Busy,
}

/// Los commits por encima de `base`, listos para ordenarlos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RebasePlan")]
pub struct RebasePlanDto {
    /// El más antiguo primero: el orden en que se aplican.
    pub commits: Vec<RebaseCommitDto>,
    /// Por qué no se puede; `null` si se puede.
    pub block: Option<RebaseBlockDto>,
}

/// Un archivo en conflicto, por trozos y en orden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ConflictFile")]
pub struct ConflictFileDto {
    pub path: String,
    /// Se devuelve al guardar: si el archivo ha cambiado mientras tanto, responde `Changed`.
    pub version: String,
    pub pieces: Vec<ConflictPieceDto>,
    /// De dónde sale cada lado: una rama o un commit con su título.
    pub current_label: String,
    pub incoming_label: String,
    /// Por qué no se puede arreglar aquí; entonces `pieces` va vacío.
    pub block: Option<ConflictBlockDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "ConflictPiece")]
pub enum ConflictPieceDto {
    Same {
        text: String,
    },
    Conflict {
        current: String,
        /// Cómo era antes de que los dos lo cambiaran, si git lo sabe.
        base: Option<String>,
        incoming: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ConflictBlock")]
pub enum ConflictBlockDto {
    Binary,
    TooBig,
    /// No es UTF-8: guardarlo desde aquí lo estropearía.
    Encoding,
    /// Un lado lo borró: solo cabe quedárselo o borrarlo.
    Deleted,
    /// Suele guardar credenciales: no se enseña.
    Sensitive,
    /// Un enlace, un submódulo o algo que no es un archivo normal.
    Special,
}

/// Qué pasaría al mezclar, sin tocar nada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "MergePreview")]
pub struct MergePreviewDto {
    /// `false` si este git no sabe comprobarlo: lo demás no dice nada.
    pub known: bool,
    /// Commits que llegarían.
    pub incoming: u32,
    /// Commits propios que la otra no tiene.
    pub own: u32,
    /// Archivos que chocarían.
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitCompare")]
pub struct GitCompareDto {
    pub files: Vec<ChangedFileDto>,
    pub more_files: bool,
    /// Commits que solo tiene `to`.
    pub ahead: u32,
    /// Commits que solo tiene `from`.
    pub behind: u32,
}

/// Un commit al que ya no lleva ninguna rama ni etiqueta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LostCommit")]
pub struct LostCommitDto {
    pub sha: String,
    pub message: String,
    pub author: String,
    #[ts(type = "number")]
    pub date: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LostCommits")]
pub struct LostCommitsDto {
    /// El más reciente primero.
    pub commits: Vec<LostCommitDto>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "IgnoreScope")]
pub enum IgnoreScopeDto {
    File,
    /// Todos los de su extensión.
    Extension,
    /// La carpeta en la que está.
    Folder,
}

/// En qué commits entró o salió un código.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CodeSearch")]
pub struct CodeSearchDto {
    /// El más reciente primero.
    pub shas: Vec<String>,
    /// Commits en los que se ha mirado.
    pub searched: u32,
    /// Ha dado tiempo a mirarlos todos.
    pub complete: bool,
}
