//! «Git local»: los repositorios de este equipo, lo que se lee de ellos y lo que se les puede pedir. Sin disco ni
//! procesos: el adaptador ejecuta `git` y aquí se entiende lo que contesta.

pub mod extra;
pub mod lockfiles;
pub mod names;
pub mod parse;
pub mod problem;
pub mod review;
pub mod risks;
pub mod tools;
pub mod versions;

use std::path::PathBuf;

use crate::detail::ChangedFile;
pub use problem::GitProblem;
pub use tools::{
    CodeSearch, Compare, ConflictFile, IgnoreScope, LostCommits, MergePreview, RebaseChoice,
    RebasePlan, RebaseStep, Rewind, RewindMode, StepKind, UndoStep, Worktree,
};

/// Archivos con cambios que se enseñan como mucho.
pub const MAX_FILES: usize = 2000;
/// Commits que se piden como mucho de una vez.
pub const MAX_HISTORY: u32 = 2000;

/// Por qué falló algo, con lo que dijo git ya limpio y recortado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitFailure {
    pub problem: GitProblem,
    pub output: Option<String>,
}

impl From<GitProblem> for GitFailure {
    fn from(problem: GitProblem) -> Self {
        Self {
            problem,
            output: None,
        }
    }
}

pub type GitResult<T> = Result<T, GitFailure>;

/// Un repositorio de la lista, tal como se guarda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRepo {
    pub id: String,
    pub path: PathBuf,
    /// El grupo elegido a mano: `None`, lo decide la ventana por el nombre; vacío, ninguno.
    pub group: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoProblem {
    Missing,
    NotARepo,
    NotTrusted,
    Unreadable,
}

/// El resumen de un repositorio en la lista.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoSummary {
    pub branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changed: u32,
    pub conflicts: u32,
    /// `propietario/nombre`.
    pub github: Option<String>,
    pub problem: Option<RepoProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRepo {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Como en [`StoredRepo::group`].
    pub group: Option<String>,
    pub summary: RepoSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRepos {
    pub git_version: Option<String>,
    pub repos: Vec<LocalRepo>,
}

/// Lo hallado al buscar en una carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub paths: Vec<PathBuf>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRepo {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub added: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRepos {
    pub folder: Option<String>,
    pub repos: Vec<FoundRepo>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Added,
    Modified,
    Deleted,
    Renamed,
    Untracked,
    TypeChanged,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitFile {
    pub path: String,
    pub previous_path: Option<String>,
    pub status: FileState,
    pub sensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBranch {
    pub name: String,
    pub sha: String,
    pub current: bool,
    pub upstream: Option<String>,
    pub upstream_gone: bool,
    pub ahead: u32,
    pub behind: u32,
    pub merged: bool,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteBranch {
    pub name: String,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    pub sha: String,
    pub message: String,
    pub created_at: i64,
    pub backup: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

/// Un repositorio abierto, sin lo que solo sabe la lista (id, nombre y carpeta).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoState {
    pub summary: RepoSummary,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub operation: Option<Operation>,
    pub staged: Vec<GitFile>,
    pub unstaged: Vec<GitFile>,
    pub conflicts: Vec<GitFile>,
    pub truncated: bool,
    pub branches: Vec<LocalBranch>,
    pub remote_branches: Vec<RemoteBranch>,
    pub remotes: Vec<String>,
    pub tags: Vec<Tag>,
    pub stashes: Vec<Stash>,
    pub author: Option<String>,
    pub signs: bool,
    pub last_message: Option<String>,
    pub last_pushed: bool,
    pub fetched_at: Option<i64>,
    /// Todas, la principal primero; vacío si solo hay una.
    pub worktrees: Vec<Worktree>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Como en [`StoredRepo::group`].
    pub group: Option<String>,
    pub repo: RepoState,
    pub undo: Option<UndoStep>,
    pub redo: Option<UndoStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalCommit {
    pub sha: String,
    pub parents: Vec<String>,
    pub message: String,
    pub author: String,
    pub date: i64,
    pub branches: Vec<String>,
    pub remote_branches: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    pub commits: Vec<LocalCommit>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalCommitDetail {
    pub sha: String,
    pub parents: Vec<String>,
    pub title: String,
    pub body: String,
    pub author: String,
    pub date: i64,
    pub files: Vec<ChangedFile>,
    pub more_files: bool,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Staged,
    Unstaged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub file: ChangedFile,
    pub hunks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameLine {
    pub line: u32,
    pub sha: Option<String>,
    pub author: String,
    pub date: Option<i64>,
    pub message: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Blame {
    pub lines: Vec<BlameLine>,
    pub withheld: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullMode {
    FastForward,
    Merge,
    Rebase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictSide {
    Current,
    Incoming,
    AsIs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
}

/// Todo lo que cambia algo. Sin `Debug`: lleva mensajes y rutas de la persona.
#[derive(Clone, PartialEq, Eq)]
pub enum GitAction {
    Stage {
        paths: Vec<String>,
    },
    StageAll,
    Unstage {
        paths: Vec<String>,
    },
    UnstageAll,
    StageHunk {
        path: String,
        hunk: String,
    },
    UnstageHunk {
        path: String,
        hunk: String,
    },
    Discard {
        paths: Vec<String>,
    },
    Commit {
        message: String,
        amend: bool,
        allow_secrets: bool,
        /// Los ids de [`extra::Person`].
        co_authors: Vec<String>,
    },
    UndoCommit,
    CreateBranch {
        name: String,
        from: Option<String>,
        switch: bool,
    },
    SwitchBranch {
        name: String,
    },
    TrackBranch {
        remote_branch: String,
    },
    RenameBranch {
        name: String,
        new_name: String,
    },
    DeleteBranch {
        name: String,
        force: bool,
    },
    Merge {
        branch: String,
    },
    Rebase {
        onto: String,
    },
    CherryPick {
        sha: String,
    },
    Revert {
        sha: String,
    },
    ResetTo {
        sha: String,
        mode: ResetMode,
    },
    ResolveConflict {
        path: String,
        side: ConflictSide,
    },
    ContinueOperation,
    AbortOperation,
    Fetch {
        any_key: bool,
    },
    Pull {
        mode: PullMode,
        any_key: bool,
    },
    Push {
        replace: bool,
        any_key: bool,
        /// Aunque los commits lleven lo que parece una credencial.
        allow_secrets: bool,
    },
    StashSave {
        message: String,
        untracked: bool,
    },
    StashApply {
        sha: String,
        remove: bool,
    },
    StashDrop {
        sha: String,
    },
    CreateTag {
        name: String,
        sha: String,
        message: Option<String>,
    },
    DeleteTag {
        name: String,
    },
    PushTag {
        name: String,
        any_key: bool,
        /// Aunque sus commits lleven lo que parece una credencial.
        allow_secrets: bool,
    },
    /// Solo unas líneas de un bloque: `lines` son sus posiciones en el bloque, contando desde 0 tras la cabecera.
    StageLines {
        path: String,
        hunk: String,
        lines: Vec<u32>,
    },
    UnstageLines {
        path: String,
        hunk: String,
        lines: Vec<u32>,
    },
    /// Descarta un bloque sin preparar; deja antes una copia del archivo en lo guardado aparte.
    DiscardHunk {
        path: String,
        hunk: String,
    },
    /// Mezcla `branch` como un solo cambio preparado, sin hacer el commit.
    SquashMerge {
        branch: String,
    },
    /// Rehace los commits por encima de `base`, en este orden. Tienen que estar todos.
    RebaseInteractive {
        base: String,
        steps: Vec<RebaseStep>,
    },
    /// Del más antiguo al más nuevo.
    CherryPickMany {
        shas: Vec<String>,
    },
    /// Guarda un archivo en conflicto ya arreglado y lo da por resuelto.
    SaveConflict {
        path: String,
        version: String,
        text: String,
    },
    /// Deja un archivo como estaba en un commit, sin preparar; si había cambios, antes guarda una copia.
    RestoreFile {
        sha: String,
        path: String,
    },
    /// Lo apunta en el `.gitignore` de la raíz; con `untrack`, además deja de seguirlo sin borrarlo del disco.
    Ignore {
        path: String,
        scope: IgnoreScope,
        untrack: bool,
    },
    DeleteRemoteBranch {
        name: String,
        any_key: bool,
    },
    /// Nunca con cambios sin guardar ni la abierta ni la principal.
    RemoveWorktree {
        worktree: String,
    },
    Undo {
        token: String,
    },
    Redo {
        token: String,
    },
}

/// Cómo acabó una acción: el estado llega también tras un fallo, si se puede leer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(Box<State>),
    Failed {
        problem: GitProblem,
        output: Option<String>,
        state: Option<Box<State>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneOutcome {
    Done(LocalRepo),
    NoFolder,
    Failed {
        problem: GitProblem,
        output: Option<String>,
    },
}

/// La carpeta con `~` en lugar de la personal, sin caracteres de control.
#[must_use]
pub fn shown_folder(path: &std::path::Path, home: Option<&std::path::Path>) -> String {
    let text = match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    };
    crate::log::sanitize(&text).replace(['\n', '\t'], " ")
}

#[must_use]
pub fn folder_name(path: &std::path::Path) -> String {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    crate::log::sanitize(&name).replace(['\n', '\t'], " ")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{folder_name, shown_folder};

    #[test]
    fn the_personal_folder_is_shown_as_a_tilde() {
        let home = Some(Path::new("/home/someone"));

        assert_eq!(
            shown_folder(Path::new("/home/someone/code/app"), home),
            "~/code/app"
        );
        assert_eq!(shown_folder(Path::new("/home/someone"), home), "~");
        assert_eq!(shown_folder(Path::new("/srv/app"), home), "/srv/app");
        assert_eq!(folder_name(Path::new("/srv/a\u{1b}[31mpp")), "app");
    }
}
