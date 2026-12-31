//! «Git local»: los repositorios de este equipo y lo que se puede hacer en ellos. Los textos (mensajes, ramas, rutas,
//! salida de git) son de terceros: van como texto plano, sin caracteres de control y con las credenciales tapadas.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::detail::ChangedFileDto;
use crate::git_tools::{GitUndoDto, GitWorktreeDto, IgnoreScopeDto, RebaseStepDto};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalRepoProblem")]
pub enum LocalRepoProblemDto {
    /// La carpeta ya no está.
    Missing,
    /// Está, pero no es un repositorio con archivos de trabajo.
    NotARepo,
    /// Git no se fía de ella: es de otra persona (`safe.directory`).
    NotTrusted,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalRepo")]
pub struct LocalRepoDto {
    /// Opaco: la ventana nunca manda rutas para actuar.
    pub id: String,
    pub name: String,
    /// Con `~` en lugar de la carpeta personal.
    pub folder: String,
    /// El grupo elegido a mano: `null`, automático por el nombre; vacío, ninguno.
    pub group: Option<String>,
    /// `null` si no está en ninguna rama.
    pub branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Archivos con cambios sin guardar en un commit.
    pub changed: u32,
    pub conflicts: u32,
    /// `propietario/nombre` si su remoto es de GitHub.
    pub github: Option<String>,
    pub problem: Option<LocalRepoProblemDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalRepos")]
pub struct LocalReposDto {
    /// `null` si git no está instalado.
    pub git_version: Option<String>,
    pub repos: Vec<LocalRepoDto>,
}

/// Un repositorio encontrado al buscar en una carpeta, sin añadir todavía.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "FoundRepo")]
pub struct FoundRepoDto {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub added: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "FoundRepos")]
pub struct FoundReposDto {
    /// `null` si se cerró el selector sin elegir.
    pub folder: Option<String>,
    pub repos: Vec<FoundRepoDto>,
    /// Había demasiadas carpetas para mirarlas todas.
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitFileStatus")]
pub enum GitFileStatusDto {
    Added,
    Modified,
    Deleted,
    Renamed,
    /// Nuevo y sin seguimiento.
    Untracked,
    /// Cambia el tipo o los permisos.
    TypeChanged,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitFile")]
pub struct GitFileDto {
    pub path: String,
    pub previous_path: Option<String>,
    pub status: GitFileStatusDto,
    /// Suele guardar credenciales: conviene no subirlo.
    pub sensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalBranch")]
pub struct LocalBranchDto {
    pub name: String,
    pub sha: String,
    pub current: bool,
    /// Su rama en el remoto; `null` si no se ha publicado.
    pub upstream: Option<String>,
    /// La del remoto se borró (lo normal tras fusionar su PR).
    pub upstream_gone: bool,
    pub ahead: u32,
    pub behind: u32,
    /// Todo lo suyo está ya en la rama actual.
    pub merged: bool,
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
}

/// Una rama del remoto, tenga o no su local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RemoteBranch")]
pub struct RemoteBranchDto {
    /// `origin/rama`.
    pub name: String,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitTag")]
pub struct GitTagDto {
    pub name: String,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitStash")]
pub struct GitStashDto {
    pub sha: String,
    pub message: String,
    #[ts(type = "number")]
    pub created_at: i64,
    /// Copia que hizo la aplicación antes de descartar.
    pub backup: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitOperation")]
pub enum GitOperationDto {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

/// Un repositorio abierto. Todo sale de una sola consulta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitState")]
pub struct GitStateDto {
    pub repo: LocalRepoDto,
    /// `null` antes del primer commit.
    pub head: Option<String>,
    /// La rama en el remoto de la actual.
    pub upstream: Option<String>,
    /// A medias, por conflictos o porque alguien la dejó así.
    pub operation: Option<GitOperationDto>,
    pub staged: Vec<GitFileDto>,
    pub unstaged: Vec<GitFileDto>,
    pub conflicts: Vec<GitFileDto>,
    /// Hay más archivos de los que se enseñan.
    pub truncated: bool,
    /// La actual primero.
    pub branches: Vec<LocalBranchDto>,
    pub remote_branches: Vec<RemoteBranchDto>,
    pub remotes: Vec<String>,
    /// La más nueva primero.
    pub tags: Vec<GitTagDto>,
    pub stashes: Vec<GitStashDto>,
    /// Quién firma los commits; `null` si git no lo sabe todavía.
    pub author: Option<String>,
    /// Git está configurado para firmar los commits.
    pub signs: bool,
    /// Mensaje del último commit, para corregirlo.
    pub last_message: Option<String>,
    /// El último commit ya está en el remoto: no conviene cambiarlo.
    pub last_pushed: bool,
    /// Cuándo se trajo del remoto por última vez.
    #[ts(type = "number | null")]
    pub fetched_at: Option<i64>,
    /// Lo último que se puede deshacer aquí; `null` si nada, o si el repositorio cambió por fuera.
    pub undo: Option<GitUndoDto>,
    pub redo: Option<GitUndoDto>,
    /// Todas, la principal primero; vacío si solo hay una.
    pub worktrees: Vec<GitWorktreeDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalCommit")]
pub struct LocalCommitDto {
    pub sha: String,
    pub parents: Vec<String>,
    pub message: String,
    pub author: String,
    #[ts(type = "number")]
    pub date: i64,
    pub branches: Vec<String>,
    pub remote_branches: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalHistory")]
pub struct LocalHistoryDto {
    /// Los hijos antes que sus padres.
    pub commits: Vec<LocalCommitDto>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalCommitDetail")]
pub struct LocalCommitDetailDto {
    pub sha: String,
    pub parents: Vec<String>,
    pub title: String,
    pub body: String,
    pub author: String,
    #[ts(type = "number")]
    pub date: i64,
    pub files: Vec<ChangedFileDto>,
    pub more_files: bool,
    /// En GitHub, si está subido y el remoto es suyo.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitArea")]
pub enum GitAreaDto {
    /// Preparado para el commit.
    Staged,
    Unstaged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalFileDiff")]
pub struct LocalFileDiffDto {
    pub file: ChangedFileDto,
    /// Uno por bloque de `file.diff`, en su orden, para prepararlos por separado; vacío si no se puede.
    pub hunks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BlameLine")]
pub struct BlameLineDto {
    pub line: u32,
    /// `null` si aún no está en ningún commit.
    pub sha: Option<String>,
    pub author: String,
    #[ts(type = "number | null")]
    pub date: Option<i64>,
    pub message: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Blame")]
pub struct BlameDto {
    /// Vacío si el archivo no se enseña (binario, enorme o de credenciales).
    pub lines: Vec<BlameLineDto>,
    pub withheld: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullMode")]
pub enum PullModeDto {
    /// Solo si no hay nada propio que mezclar.
    FastForward,
    Merge,
    Rebase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ConflictSide")]
pub enum ConflictSideDto {
    /// Lo de la rama en la que se está.
    Current,
    /// Lo que llega.
    Incoming,
    /// Como está ahora el archivo, ya arreglado a mano.
    AsIs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ResetMode")]
pub enum ResetModeDto {
    /// Los cambios de los commits quitados quedan preparados.
    Soft,
    /// Quedan sin preparar.
    Mixed,
}

/// Todo lo que cambia algo. Una sola orden: el núcleo valida cada campo y nunca salta la firma ni los *hooks*.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[ts(export, rename = "GitAction")]
pub enum GitActionDto {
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
    /// Deja antes una copia en lo guardado aparte.
    Discard {
        paths: Vec<String>,
    },
    Commit {
        message: String,
        amend: bool,
        /// Ya se avisó de que parece haber credenciales y se quiere seguir.
        allow_secrets: bool,
        /// Los `id` de `GitPerson` con quienes se ha hecho.
        co_authors: Vec<String>,
    },
    /// Quita el último commit y deja sus cambios preparados.
    UndoCommit,
    CreateBranch {
        name: String,
        from: Option<String>,
        switch: bool,
    },
    SwitchBranch {
        name: String,
    },
    /// Crea la local de una del remoto y cambia a ella.
    TrackBranch {
        remote_branch: String,
    },
    RenameBranch {
        name: String,
        new_name: String,
    },
    /// Sin `force`, git se niega si perdería commits.
    DeleteBranch {
        name: String,
        force: bool,
    },
    /// Mezcla `branch` en la actual.
    Merge {
        branch: String,
    },
    /// Recoloca la actual encima de `onto`.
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
        mode: ResetModeDto,
    },
    ResolveConflict {
        path: String,
        side: ConflictSideDto,
    },
    ContinueOperation,
    AbortOperation,
    Fetch {
        any_key: bool,
    },
    Pull {
        mode: PullModeDto,
        any_key: bool,
    },
    /// Publica la rama si aún no está en el remoto.
    Push {
        /// Reescribe la del remoto, solo si nadie más ha subido nada (`--force-with-lease`).
        replace: bool,
        any_key: bool,
        /// Sube aunque los commits lleven lo que parece una credencial.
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
        steps: Vec<RebaseStepDto>,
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
        scope: IgnoreScopeDto,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitProblem")]
pub enum GitProblemDto {
    GitMissing,
    RepoUnavailable,
    /// Un nombre, una ruta o un mensaje que no vale.
    Invalid,
    /// Lo que se veía ya no es lo que hay: volver a mirar.
    Changed,
    NothingToCommit,
    /// Falta el nombre o el correo en git.
    NoAuthor,
    /// Lo preparado parece llevar credenciales: `output` dice en qué archivos.
    Secrets,
    SigningFailed,
    HookFailed,
    Conflicts,
    /// Hay cambios sin guardar que se perderían.
    DirtyTree,
    /// Pisaría archivos que git ignora (un `.env`) y no hay copia de ellos: `output` dice cuáles.
    IgnoredFiles,
    /// La aplicación no lo hace aquí por seguridad (submódulos, clon superficial…).
    NotPossible,
    /// El parche no encaja con lo que hay en la carpeta.
    PatchRejected,
    BranchExists,
    BranchNotMerged,
    /// En el remoto hay commits que faltan aquí.
    RemoteAhead,
    /// Los dos lados tienen commits propios.
    Diverged,
    NoRemote,
    /// El agente SSH no tiene claves: no se ha llegado a conectar.
    AgentEmpty,
    AuthFailed,
    Network,
    /// El remoto lo rechaza (rama protegida, permisos).
    Rejected,
    TimedOut,
    Cancelled,
    /// Otro programa está usando el repositorio (`index.lock`).
    Locked,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "GitOutcome")]
pub enum GitOutcomeDto {
    /// Cómo queda el repositorio.
    Done { state: Box<GitStateDto> },
    /// `state` también llega, si se pudo leer: tras un conflicto, el repositorio ha cambiado.
    Failed {
        problem: GitProblemDto,
        /// Lo que dijo git, recortado.
        output: Option<String>,
        state: Option<Box<GitStateDto>>,
    },
}

/// Lo que se añade a la lista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "CloneOutcome")]
pub enum CloneOutcomeDto {
    Done {
        repo: LocalRepoDto,
    },
    /// Se cerró el selector de carpeta sin elegir.
    NoFolder,
    Failed {
        problem: GitProblemDto,
        output: Option<String>,
    },
}
