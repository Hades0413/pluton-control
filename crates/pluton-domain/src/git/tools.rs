//! Lo avanzado: recolocar a mano, conflictos por trozos, comparar, deshacer y recuperar.

use crate::detail::ChangedFile;

/// Lo último que hizo la aplicación en un repositorio y se puede deshacer (o rehacer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStep {
    /// Se devuelve tal cual al pulsar: si ya no es lo último, responde `Changed`.
    pub token: String,
    pub step: StepKind,
    /// La rama o el commit de que se trata, para decirlo.
    pub subject: String,
    /// Lo que se cambiaría ya está en el remoto: hay que confirmarlo.
    pub pushed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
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
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "son hechos independientes, no estados que se excluyan"
)]
pub struct Worktree {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebaseChoice {
    Pick,
    /// Con otro mensaje.
    Reword,
    /// Se une al anterior y se juntan los mensajes (o vale `message`).
    Squash,
    /// Se une al anterior y su mensaje se descarta.
    Fixup,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseStep {
    pub sha: String,
    pub choice: RebaseChoice,
    /// Obligatorio en `reword`; opcional en `squash`; en los demás, `null`.
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseCommit {
    pub sha: String,
    /// Entero, para corregirlo.
    pub message: String,
    pub author: String,
    pub date: i64,
    pub pushed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebaseBlock {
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebasePlan {
    /// El más antiguo primero: el orden en que se aplican.
    pub commits: Vec<RebaseCommit>,
    /// Por qué no se puede; `null` si se puede.
    pub block: Option<RebaseBlock>,
}

/// Un archivo en conflicto, por trozos y en orden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictFile {
    pub path: String,
    /// Se devuelve al guardar: si el archivo ha cambiado mientras tanto, responde `Changed`.
    pub version: String,
    pub pieces: Vec<ConflictPiece>,
    /// De dónde sale cada lado: una rama o un commit con su título.
    pub current_label: String,
    pub incoming_label: String,
    /// Por qué no se puede arreglar aquí; entonces `pieces` va vacío.
    pub block: Option<ConflictBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictPiece {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictBlock {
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePreview {
    /// `false` si este git no sabe comprobarlo: lo demás no dice nada.
    pub known: bool,
    /// Commits que llegarían.
    pub incoming: u32,
    /// Commits propios que la otra no tiene.
    pub own: u32,
    /// Archivos que chocarían.
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compare {
    pub files: Vec<ChangedFile>,
    pub more_files: bool,
    /// Commits que solo tiene `to`.
    pub ahead: u32,
    /// Commits que solo tiene `from`.
    pub behind: u32,
}

/// Un commit al que ya no lleva ninguna rama ni etiqueta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostCommit {
    pub sha: String,
    pub message: String,
    pub author: String,
    pub date: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostCommits {
    /// El más reciente primero.
    pub commits: Vec<LostCommit>,
    pub truncated: bool,
}

/// En qué commits entró o salió un código.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSearch {
    /// El más reciente primero.
    pub shas: Vec<String>,
    /// Commits en los que se ha mirado.
    pub searched: u32,
    /// Ha dado tiempo a mirarlos todos.
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreScope {
    File,
    /// Todos los de su extensión.
    Extension,
    /// La carpeta en la que está.
    Folder,
}

/// Cómo se mueve la rama actual al deshacer o rehacer. Nunca `--hard`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewindMode {
    /// Git se niega si se perdería algo sin guardar.
    Keep,
    Soft,
    Mixed,
}

/// Lo que hay que pedirle a git para deshacer o rehacer. Los sha son los que se esperan ver: si no, no se toca nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rewind {
    Reset {
        mode: RewindMode,
        /// `None`: la rama aún no tiene ningún commit.
        from: Option<String>,
        /// `None`: la rama vuelve a no tener ningún commit.
        to: Option<String>,
    },
    Switch {
        /// `None`: sin rama, en `sha`.
        branch: Option<String>,
        sha: String,
    },
    CreateBranch {
        name: String,
        sha: String,
        upstream: Option<String>,
        switch: bool,
    },
    DeleteBranch {
        name: String,
        sha: String,
        /// Antes de borrarla, pasar aquí (rama o commit suelto).
        switch_to: Option<(Option<String>, String)>,
    },
    RenameBranch {
        from: String,
        to: String,
        sha: String,
    },
}
