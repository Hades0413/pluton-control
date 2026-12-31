//! «Git local»: órdenes finas sobre [`LocalGit`]. Los procesos y el disco van siempre fuera del `runtime`; la ventana
//! manda ids, nunca carpetas.

use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use pluton_adapters::desktop_bus::{self, Pick};
use pluton_adapters::{GitCli, LocalState};
use pluton_application::{LocalGit, LocalGitError};
use pluton_contract::{
    BlameDto, CloneOutcomeDto, CodeSearchDto, CommandErrorDto, CommitHelpDto, ConflictFileDto,
    ErrorCodeDto, FoundReposDto, GitActionDto, GitAreaDto, GitCompareDto, GitDependencyReportDto,
    GitImageSourceDto, GitImagesDto, GitOutcomeDto, GitReviewDto, GitReviewScopeDto, LocalAppDto,
    LocalCommitDetailDto, LocalFileDiffDto, LocalHistoryDto, LocalRepoDto, LocalReposDto,
    LostCommitsDto, MergePreviewDto, PullPreviewDto, RebasePlanDto,
};
use pluton_domain::git::{GitAction, GitProblem};
use pluton_domain::id::RepoId;
use pluton_domain::preferences::Language;
use tauri::State;

use crate::launch;
use crate::session::{Session, parse_id};
use crate::settings::Desktop;

type Answer<T> = Result<T, CommandErrorDto>;
type Desk<'a> = State<'a, Arc<GitDesk>>;
type Git = LocalGit<GitCli, LocalState>;

/// El selector de carpetas o archivos, con su título.
pub type Picker =
    fn(&'static str, Pick) -> Pin<Box<dyn Future<Output = Result<Option<PathBuf>, ()>> + Send>>;
type Opener = fn(&str) -> io::Result<()>;

/// El del escritorio, por el portal.
pub fn pick(
    title: &'static str,
    what: Pick,
) -> Pin<Box<dyn Future<Output = Result<Option<PathBuf>, ()>> + Send>> {
    Box::pin(async move {
        let bus = desktop_bus::session_bus().await.ok_or(())?;
        desktop_bus::pick(&bus, title, what).await.map_err(|_| ())
    })
}

pub struct GitDesk {
    git: Arc<Git>,
    picker: Picker,
    opener: Opener,
}

impl GitDesk {
    pub fn new(git: Git, picker: Picker, opener: Opener) -> Self {
        Self {
            git: Arc::new(git),
            picker,
            opener,
        }
    }

    async fn pick(&self, language: Language) -> Answer<Option<PathBuf>> {
        self.pick_what(language, Pick::Folder).await
    }

    async fn pick_what(&self, language: Language, what: Pick) -> Answer<Option<PathBuf>> {
        let title = match (language, what) {
            (Language::Spanish, Pick::Folder) => "Elige una carpeta",
            (Language::English, Pick::Folder) => "Choose a folder",
            (Language::Spanish, Pick::File) => "Elige un parche",
            (Language::English, Pick::File) => "Choose a patch",
        };
        Ok((self.picker)(title, what)
            .await
            .map_err(|()| ErrorCodeDto::SourceUnavailable)?)
    }

    /// En un hilo propio: aquí se lanzan procesos.
    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Git) -> Result<T, LocalGitError> + Send + 'static,
    ) -> Answer<T> {
        let git = Arc::clone(&self.git);
        let done = tauri::async_runtime::spawn_blocking(move || work(&git));
        Ok(done
            .await
            .map_err(|_| ErrorCodeDto::Internal)?
            .map_err(|error| code(&error))?)
    }
}

fn code(error: &LocalGitError) -> ErrorCodeDto {
    match *error {
        LocalGitError::NotFound | LocalGitError::Git(GitProblem::Changed) => ErrorCodeDto::NotFound,
        LocalGitError::Store => ErrorCodeDto::StateNotSaved,
        LocalGitError::Git(GitProblem::Invalid) => ErrorCodeDto::InvalidId,
        LocalGitError::Git(GitProblem::GitMissing | GitProblem::RepoUnavailable) => {
            ErrorCodeDto::SourceUnavailable
        }
        LocalGitError::Git(_) => ErrorCodeDto::Internal,
    }
}

#[tauri::command]
pub async fn list_local_repos(desk: Desk<'_>) -> Answer<LocalReposDto> {
    Ok(desk.blocking(Git::list).await?.into())
}

#[tauri::command]
pub async fn find_local_repos(
    desk: Desk<'_>,
    desktop: State<'_, Arc<Desktop>>,
) -> Answer<FoundReposDto> {
    let folder = desk.pick(desktop.preferences().language).await?;
    Ok(desk
        .blocking(move |git| git.find(folder.as_deref()))
        .await?
        .into())
}

#[tauri::command]
pub async fn add_local_repos(desk: Desk<'_>, ids: Vec<String>) -> Answer<LocalReposDto> {
    Ok(desk.blocking(move |git| git.add(&ids)).await?.into())
}

#[tauri::command]
pub async fn remove_local_repo(desk: Desk<'_>, id: String) -> Answer<LocalReposDto> {
    Ok(desk.blocking(move |git| git.remove(&id)).await?.into())
}

/// El grupo en el que se ven: `None`, automático; vacío, ninguno.
#[tauri::command]
pub async fn group_local_repos(
    desk: Desk<'_>,
    ids: Vec<String>,
    group: Option<String>,
) -> Answer<LocalReposDto> {
    Ok(desk
        .blocking(move |git| git.group(&ids, group.as_deref()))
        .await?
        .into())
}

/// Con el `git` y las claves de la persona: el token de la aplicación no interviene.
#[tauri::command]
pub async fn clone_repo(
    desk: Desk<'_>,
    desktop: State<'_, Arc<Desktop>>,
    session: State<'_, Arc<Session>>,
    repo_id: String,
    ssh: bool,
) -> Answer<CloneOutcomeDto> {
    let id = RepoId(parse_id(&repo_id)?);
    let (owner, name) = session.running().await?.backend.clone_source(id).await?;
    let parent = desk.pick(desktop.preferences().language).await?;
    Ok(desk
        .blocking(move |git| Ok(git.clone_repo(&repo_id, &owner, &name, ssh, parent.as_deref())))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_git_state(desk: Desk<'_>, id: String) -> Answer<GitOutcomeDto> {
    Ok(desk.blocking(move |git| git.state(&id)).await?.into())
}

#[tauri::command]
pub async fn get_local_history(
    desk: Desk<'_>,
    id: String,
    limit: u32,
    path: Option<String>,
    focused: bool,
) -> Answer<LocalHistoryDto> {
    Ok(desk
        .blocking(move |git| git.history(&id, limit, path.as_deref(), focused))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_local_commit(
    desk: Desk<'_>,
    id: String,
    sha: String,
) -> Answer<LocalCommitDetailDto> {
    Ok(desk
        .blocking(move |git| git.commit(&id, &sha))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_local_diff(
    desk: Desk<'_>,
    id: String,
    area: GitAreaDto,
    path: String,
    spaces: bool,
) -> Answer<LocalFileDiffDto> {
    Ok(desk
        .blocking(move |git| git.diff(&id, area.into(), &path, spaces))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_blame(desk: Desk<'_>, id: String, path: String) -> Answer<BlameDto> {
    Ok(desk
        .blocking(move |git| git.blame(&id, &path))
        .await?
        .into())
}

#[tauri::command]
pub async fn git_act(desk: Desk<'_>, id: String, action: GitActionDto) -> Answer<GitOutcomeDto> {
    let action = GitAction::from(action);
    Ok(desk
        .blocking(move |git| git.act(&id, &action))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_rebase_plan(desk: Desk<'_>, id: String, base: String) -> Answer<RebasePlanDto> {
    Ok(desk
        .blocking(move |git| git.rebase_plan(&id, &base))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_conflict(desk: Desk<'_>, id: String, path: String) -> Answer<ConflictFileDto> {
    Ok(desk
        .blocking(move |git| git.conflict(&id, &path))
        .await?
        .into())
}

#[tauri::command]
pub async fn preview_merge(desk: Desk<'_>, id: String, branch: String) -> Answer<MergePreviewDto> {
    Ok(desk
        .blocking(move |git| git.preview_merge(&id, &branch))
        .await?
        .into())
}

#[tauri::command]
pub async fn compare_commits(
    desk: Desk<'_>,
    id: String,
    from: String,
    to: Option<String>,
    spaces: bool,
) -> Answer<GitCompareDto> {
    Ok(desk
        .blocking(move |git| git.compare(&id, &from, to.as_deref(), spaces))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_lost_commits(desk: Desk<'_>, id: String) -> Answer<LostCommitsDto> {
    Ok(desk
        .blocking(move |git| git.lost_commits(&id))
        .await?
        .into())
}

/// En qué commits entró o salió un código.
#[tauri::command]
pub async fn search_local_code(desk: Desk<'_>, id: String, text: String) -> Answer<CodeSearchDto> {
    Ok(desk
        .blocking(move |git| git.search_code(&id, &text))
        .await?
        .into())
}

/// La persona elige la carpeta. Contesta el nombre del archivo; nada si cierra el selector.
#[tauri::command]
pub async fn save_patch(
    desk: Desk<'_>,
    desktop: State<'_, Arc<Desktop>>,
    id: String,
    sha: String,
) -> Answer<Option<String>> {
    let folder = desk.pick(desktop.preferences().language).await?;
    desk.blocking(move |git| git.save_patch(&id, &sha, folder.as_deref()))
        .await
}

/// La persona elige el archivo; la ventana no ve ni manda rutas.
#[tauri::command]
pub async fn apply_patch(
    desk: Desk<'_>,
    desktop: State<'_, Arc<Desktop>>,
    id: String,
) -> Answer<GitOutcomeDto> {
    let file = desk
        .pick_what(desktop.preferences().language, Pick::File)
        .await?;
    Ok(desk
        .blocking(move |git| git.apply_patch(&id, file.as_deref()))
        .await?
        .into())
}

/// Sin salir del equipo.
#[tauri::command]
pub async fn review_repo(
    desk: Desk<'_>,
    id: String,
    scope: GitReviewScopeDto,
) -> Answer<GitReviewDto> {
    Ok(desk
        .blocking(move |git| git.review(&id, scope.into()))
        .await?
        .into())
}

/// Solo a petición: envía nombres y versiones. Los archivos se leen en un hilo aparte y la red se espera sin él.
#[tauri::command]
pub async fn check_dependencies(
    desk: Desk<'_>,
    session: State<'_, Arc<Session>>,
    id: String,
) -> Answer<GitDependencyReportDto> {
    let declared = desk.blocking(move |git| git.packages(&id)).await?;
    Ok(session
        .running()
        .await?
        .backend
        .check_dependencies(declared)
        .await?)
}

/// La persona elige dónde se crea; la ventana no ve ni manda carpetas.
#[tauri::command]
pub async fn add_worktree(
    desk: Desk<'_>,
    desktop: State<'_, Arc<Desktop>>,
    id: String,
    branch: String,
) -> Answer<GitOutcomeDto> {
    let parent = desk.pick(desktop.preferences().language).await?;
    Ok(desk
        .blocking(move |git| git.add_worktree(&id, &branch, parent.as_deref()))
        .await?
        .into())
}

#[tauri::command]
pub async fn open_worktree(desk: Desk<'_>, id: String, worktree: String) -> Answer<LocalRepoDto> {
    Ok(desk
        .blocking(move |git| git.open_worktree(&id, &worktree))
        .await?
        .into())
}

/// Corta la acción en marcha de ese repositorio (o el clonado de ese repositorio de GitHub).
#[tauri::command]
pub async fn cancel_git(desk: Desk<'_>, id: String) -> Answer<()> {
    desk.git.cancel(&id);
    Ok(())
}

#[tauri::command]
pub async fn open_local_folder(desk: Desk<'_>, id: String) -> Answer<()> {
    let folder = desk.blocking(move |git| git.folder(&id)).await?;
    let folder = folder.to_str().ok_or(ErrorCodeDto::OpenLinkFailed)?;
    Ok((desk.opener)(folder).map_err(|_| ErrorCodeDto::OpenLinkFailed)?)
}

/// Los programas de este equipo con los que se puede abrir un repositorio.
#[tauri::command]
pub async fn list_local_apps() -> Answer<Vec<LocalAppDto>> {
    Ok(tauri::async_runtime::spawn_blocking(launch::installed)
        .await
        .map_err(|_| ErrorCodeDto::Internal)?)
}

#[tauri::command]
pub async fn open_local_in(
    desk: Desk<'_>,
    id: String,
    app: String,
    path: Option<String>,
) -> Answer<()> {
    let (folder, file) = desk
        .blocking(move |git| {
            let file = path.map(|path| git.file(&id, &path)).transpose()?;
            Ok((git.folder(&id)?, file))
        })
        .await?;
    Ok(
        tauri::async_runtime::spawn_blocking(move || launch::open(&app, &folder, file.as_deref()))
            .await
            .map_err(|_| ErrorCodeDto::Internal)?
            .map_err(|_| ErrorCodeDto::OpenLinkFailed)?,
    )
}

/// La persona elige dónde: la ventana solo manda el nombre.
#[tauri::command]
pub async fn create_local_repo(
    desk: Desk<'_>,
    desktop: State<'_, Arc<Desktop>>,
    name: String,
) -> Answer<CloneOutcomeDto> {
    let parent = desk.pick(desktop.preferences().language).await?;
    Ok(desk
        .blocking(move |git| Ok(git.create(&name, parent.as_deref())))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_commit_help(desk: Desk<'_>, id: String) -> Answer<CommitHelpDto> {
    Ok(desk.blocking(move |git| git.commit_help(&id)).await?.into())
}

#[tauri::command]
pub async fn get_pull_preview(desk: Desk<'_>, id: String, base: String) -> Answer<PullPreviewDto> {
    Ok(desk
        .blocking(move |git| git.pull_preview(&id, &base))
        .await?
        .into())
}

#[tauri::command]
pub async fn get_local_images(
    desk: Desk<'_>,
    id: String,
    source: GitImageSourceDto,
    path: String,
    previous: Option<String>,
) -> Answer<GitImagesDto> {
    let source = source.into();
    Ok(desk
        .blocking(move |git| git.images(&id, &source, &path, previous.as_deref()))
        .await?
        .into())
}
