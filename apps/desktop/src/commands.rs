//! Órdenes Tauri, finas: cada una nueva va en [`handler`], `build.rs` y la capability.

use std::sync::Arc;
use std::time::Duration;

use pluton_adapters::{BuildInfo, LabelsEdit, LocalConfig};
use pluton_application::{GetAppInfo, Refresh, SecretString, StepRef};
use pluton_contract::{
    AccountsReportDto, AiModelDto, AiPreviewDto, AiSubjectDto, AiUpdateDto, AppInfoDto,
    AppStatusDto, AssistantDto, AuditReportDto, AuditRuleDto, BranchGraphDto, CalendarDto,
    CalendarExportDto, CiReportDto, CommandErrorDto, CommitDetailDto, ConnectedAccountDto,
    DataStatusDto, DependencyAlertDetailDto, DeviceCodeDto, DownloadProgressDto, ErrorCodeDto,
    ExpirationDraftDto, FeatureCodeDto, FeatureErrorDto, FontsDto, GitHubAppDto,
    GitHubInstallationDto, InventoryDto, LabelDto, NoteSettingsDto, PostponeDto,
    PreferenceChangeDto, PullRequestDetailDto, PullsReportDto, RemovedAccountDto, RepoOverviewDto,
    RepoSharingDto, ReposReportDto, RuleLevelDto, RunHistoryDto, RunUpdateDto, ScopeDto,
    SecretAlertDetailDto, SecretCodeDto, SettingsDto, StepLogDto, SyncActivityDto, SyncRequestDto,
    TodayReportDto, UpdateInstallDto, UpdateStatusDto, WorkflowFileDto, WrittenNoteDto,
};
use pluton_domain::account::is_owner_name;
use pluton_domain::commit::is_commit_sha;
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::labels::Scope;
use pluton_domain::link::GitHubUrl;
use serde::{Deserialize, Deserializer};
use tauri::ipc::{Channel, Invoke};
use tauri::{Runtime, State};

use crate::backend::Backend;
use crate::session::{Session, parse_id};
use crate::settings::{Desktop, fonts_dto};
use crate::update::{Updater, progress_dto};

type Answer<T> = Result<T, CommandErrorDto>;
type App<'a> = State<'a, Arc<Session>>;
type Preferences<'a> = State<'a, Arc<Desktop>>;
type Update<'a> = State<'a, Arc<Updater>>;

/// El nombre de repositorio más largo que admite GitHub.
const MAX_REPO_NAME: usize = 100;
/// Si `fc-list` tarda más, la lista se queda vacía.
const FONTS: Duration = Duration::from_secs(5);

/// La única lista de órdenes que atiende la aplicación.
#[expect(
    clippy::too_many_lines,
    reason = "es la lista de las órdenes, una por línea"
)]
pub fn handler<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        app_info,
        get_app_status,
        get_today,
        list_repos,
        get_ci,
        get_data_status,
        list_accounts,
        connect_account,
        disconnect_account,
        read_step_log,
        watch_run,
        unwatch_run,
        sync_now,
        get_sync_activity,
        open_link,
        get_settings,
        set_preference,
        reset_preferences,
        set_autostart,
        list_fonts,
        get_dependency_alert,
        get_secret_alert,
        get_secret_code,
        get_pull_request,
        get_workflow_file,
        get_run_history,
        get_branch_graph,
        get_commit,
        list_pull_requests,
        get_repo_overview,
        check_update,
        get_update_install,
        download_update,
        cancel_update_download,
        open_update,
        postpone_items,
        restore_items,
        set_exclusion,
        set_labels,
        get_assistant,
        set_ai_key,
        delete_ai_key,
        list_ai_models,
        get_ai_sharing,
        set_ai_included,
        prepare_ai,
        send_ai,
        stop_ai,
        reset_ai,
        get_note_settings,
        write_note,
        get_github_app,
        start_github_login,
        wait_github_login,
        cancel_github_login,
        list_github_installations,
        connect_with_github,
        sign_out_github,
        crate::remote::get_remote_powers,
        crate::remote::act_on_github,
        crate::remote::get_remote_history,
        crate::remote::list_token_owners,
        crate::remote::connect_same_token,
        crate::extras::get_trends,
        crate::extras::get_themes,
        crate::extras::import_theme,
        crate::extras::export_theme,
        crate::extras::get_pc,
        crate::release::release_window,
        get_audit,
        run_audit,
        set_audit_rule,
        get_calendar,
        save_expiration,
        delete_expiration,
        export_calendar,
        get_inventory,
        set_repo_kept,
        set_inventory_months,
        crate::git::list_local_repos,
        crate::git::find_local_repos,
        crate::git::add_local_repos,
        crate::git::remove_local_repo,
        crate::git::group_local_repos,
        crate::git::clone_repo,
        crate::git::get_git_state,
        crate::git::get_local_history,
        crate::git::get_local_commit,
        crate::git::get_local_diff,
        crate::git::get_blame,
        crate::git::git_act,
        crate::git::cancel_git,
        crate::git::open_local_folder,
        crate::git::get_rebase_plan,
        crate::git::get_conflict,
        crate::git::preview_merge,
        crate::git::compare_commits,
        crate::git::get_lost_commits,
        crate::git::search_local_code,
        crate::git::save_patch,
        crate::git::apply_patch,
        crate::git::add_worktree,
        crate::git::open_worktree,
        crate::git::review_repo,
        crate::git::check_dependencies,
        crate::git::list_local_apps,
        crate::git::open_local_in,
        crate::git::create_local_repo,
        crate::git::get_commit_help,
        crate::git::get_pull_preview,
        crate::git::get_local_images,
    ]
}

/// El token tal como llega: pasa a `SecretString` al leerlo, y un tipo equivocado no se repite en el error.
pub struct Token(SecretString);

impl<'de> Deserialize<'de> for Token {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)
            .map(|text| Self(SecretString::from(text)))
            .map_err(|_| serde::de::Error::custom("invalid token"))
    }
}

/// `async` para que no corra en el hilo principal.
#[tauri::command(async)]
pub fn app_info() -> AppInfoDto {
    GetAppInfo::new(BuildInfo).execute().into()
}

#[tauri::command]
pub async fn get_app_status(session: App<'_>) -> Answer<AppStatusDto> {
    Ok(session.app_status().await)
}

#[tauri::command]
pub async fn get_today(session: App<'_>) -> Answer<TodayReportDto> {
    Ok(session.running().await?.backend.today().await?)
}

#[tauri::command]
pub async fn list_repos(session: App<'_>) -> Answer<ReposReportDto> {
    Ok(session.running().await?.backend.repos().await?)
}

#[tauri::command]
pub async fn get_ci(session: App<'_>) -> Answer<CiReportDto> {
    Ok(session.running().await?.backend.ci().await?)
}

#[tauri::command]
pub async fn get_data_status(session: App<'_>) -> Answer<DataStatusDto> {
    Ok(session.running().await?.backend.data_status().await?)
}

#[tauri::command]
pub async fn list_accounts(session: App<'_>) -> Answer<AccountsReportDto> {
    Ok(session.running().await?.backend.accounts().await?)
}

#[tauri::command]
pub async fn connect_account(
    session: App<'_>,
    owner: String,
    token: Token,
) -> Answer<ConnectedAccountDto> {
    Ok(session.connect(&owner, token.0).await?)
}

#[tauri::command]
pub async fn disconnect_account(session: App<'_>, account_id: String) -> Answer<RemovedAccountDto> {
    Ok(session.disconnect(&account_id).await?)
}

#[tauri::command]
pub async fn read_step_log(
    session: App<'_>,
    repo_id: String,
    run_id: String,
    job_id: String,
    step: u32,
) -> Answer<StepLogDto> {
    let step = StepRef {
        repo: RepoId(parse_id(&repo_id)?),
        run: RunId(parse_id(&run_id)?),
        job: JobId(parse_id(&job_id)?),
        step,
    };
    Ok(session.running().await?.backend.step_log(step).await?)
}

#[tauri::command]
pub async fn get_workflow_file(
    session: App<'_>,
    repo_id: String,
    run_id: String,
    path: Option<String>,
) -> Answer<WorkflowFileDto> {
    let (repo, run) = (RepoId(parse_id(&repo_id)?), RunId(parse_id(&run_id)?));
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.workflow_file(repo, run, path).await?)
}

#[tauri::command]
pub async fn get_run_history(
    session: App<'_>,
    repo_id: String,
    run_id: String,
) -> Answer<RunHistoryDto> {
    let (repo, run) = (RepoId(parse_id(&repo_id)?), RunId(parse_id(&run_id)?));
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.run_history(repo, run).await?)
}

#[tauri::command]
pub async fn get_branch_graph(session: App<'_>, repo_id: String) -> Answer<BranchGraphDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.branch_graph(repo).await?)
}

#[tauri::command]
pub async fn get_commit(session: App<'_>, repo_id: String, sha: String) -> Answer<CommitDetailDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    if !is_commit_sha(&sha) {
        return Err(ErrorCodeDto::InvalidId.into());
    }
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.commit(repo, sha).await?)
}

#[tauri::command]
pub async fn list_pull_requests(session: App<'_>) -> Answer<PullsReportDto> {
    Ok(session.running().await?.backend.pull_requests().await?)
}

#[tauri::command]
pub async fn get_repo_overview(session: App<'_>, repo_id: String) -> Answer<RepoOverviewDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.repo_overview(repo).await?)
}

#[tauri::command]
pub async fn get_dependency_alert(
    session: App<'_>,
    repo_id: String,
    number: u32,
) -> Answer<DependencyAlertDetailDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.dependency_alert(repo, number).await?)
}

#[tauri::command]
pub async fn get_secret_alert(
    session: App<'_>,
    repo_id: String,
    number: u32,
) -> Answer<SecretAlertDetailDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.secret_alert(repo, number).await?)
}

#[tauri::command]
pub async fn get_secret_code(
    session: App<'_>,
    repo_id: String,
    number: u32,
    location: u32,
    expand: u32,
) -> Answer<SecretCodeDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.secret_code(repo, number, location, expand).await?)
}

#[tauri::command]
pub async fn get_pull_request(
    session: App<'_>,
    repo_id: String,
    number: u32,
) -> Answer<PullRequestDetailDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let backend = Arc::clone(&session.running().await?.backend);
    Ok(backend.pull_request(repo, number).await?)
}

/// Solo local: GitHub no se entera.
#[tauri::command]
pub async fn postpone_items(session: App<'_>, keys: Vec<String>, how: PostponeDto) -> Answer<u32> {
    Ok(session.postpone(keys, how.into()).await?)
}

#[tauri::command]
pub async fn restore_items(session: App<'_>, keys: Vec<String>) -> Answer<()> {
    Ok(session.restore(keys).await?)
}

/// Un propietario o repositorio bien escrito.
fn scope(target: ScopeDto) -> Answer<Scope> {
    let repo_ok = target.repo.as_deref().is_none_or(|name| {
        !name.is_empty()
            && name.len() <= MAX_REPO_NAME
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    });
    if !is_owner_name(&target.owner) || !repo_ok {
        return Err(ErrorCodeDto::InvalidOwner.into());
    }
    Ok(target.into())
}

#[tauri::command]
pub async fn set_exclusion(
    desktop: Preferences<'_>,
    session: App<'_>,
    target: ScopeDto,
    excluded: bool,
) -> Answer<SettingsDto> {
    let target = scope(target)?;
    let change = if excluded {
        LabelsEdit::Exclude(target)
    } else {
        LabelsEdit::Include(target)
    };
    let settings = on_disk(desktop.inner(), move |desktop| desktop.edit_labels(&change)).await?;
    session.labels_changed().await?;
    Ok(settings)
}

#[tauri::command]
pub async fn set_labels(
    desktop: Preferences<'_>,
    session: App<'_>,
    target: ScopeDto,
    labels: Vec<LabelDto>,
) -> Answer<SettingsDto> {
    let labels = labels.into_iter().map(Into::into).collect();
    let change = LabelsEdit::SetLabels(scope(target)?, labels);
    let settings = on_disk(desktop.inner(), move |desktop| desktop.edit_labels(&change)).await?;
    session.changed();
    Ok(settings)
}

/// Con `force` lo pide la persona; sin él se pregunta como mucho una vez al día.
#[tauri::command]
pub async fn check_update(session: App<'_>, force: bool) -> Answer<UpdateStatusDto> {
    Ok(session.running().await?.backend.check_update(force).await?)
}

#[tauri::command]
pub async fn get_update_install(updater: Update<'_>) -> Answer<UpdateInstallDto> {
    Ok(updater.state())
}

/// Solo porque la persona lo pide: nada se descarga solo.
#[tauri::command]
pub async fn download_update(
    session: App<'_>,
    updater: Update<'_>,
    on_progress: Channel<DownloadProgressDto>,
) -> Answer<UpdateInstallDto> {
    let backend = Arc::clone(&session.running().await?.backend);
    let shared = Arc::clone(updater.inner());
    let task = tokio::spawn(async move {
        let send = move |received, total| {
            // Sin nadie escuchando, la descarga sigue: se puede volver a la pantalla.
            on_progress.send(progress_dto(received, total)).ok();
        };
        backend
            .download_update(shared.vault(), Box::new(send))
            .await
    });
    updater.started(task.abort_handle());
    let ready = task.await.map_err(|_| ErrorCodeDto::Cancelled)??;
    updater.finished(ready);
    Ok(updater.state())
}

#[tauri::command]
pub async fn cancel_update_download(updater: Update<'_>) -> Answer<()> {
    updater.cancel();
    Ok(())
}

/// Con el instalador del sistema, que es quien pide la contraseña.
#[tauri::command]
pub async fn open_update(updater: Update<'_>) -> Answer<()> {
    let updater = Arc::clone(updater.inner());
    // Vuelve a leer el archivo entero.
    let opened = tauri::async_runtime::spawn_blocking(move || updater.open()).await;
    Ok(opened.map_err(|_| ErrorCodeDto::Internal)??)
}

#[tauri::command]
pub async fn watch_run(
    session: App<'_>,
    repo_id: String,
    run_id: String,
    on_update: Channel<RunUpdateDto>,
) -> Answer<u32> {
    let send = move |update| on_update.send(update).is_ok();
    Ok(session.watch_run(&repo_id, &run_id, send).await?)
}

#[tauri::command]
pub async fn unwatch_run(session: App<'_>, watch_id: u32) -> Answer<()> {
    session.unwatch_run(watch_id);
    Ok(())
}

#[tauri::command]
pub async fn sync_now(session: App<'_>) -> Answer<SyncRequestDto> {
    Ok(match session.sync_now().await? {
        Refresh::Accepted => SyncRequestDto {
            accepted: true,
            retry_after_secs: 0,
        },
        Refresh::TooSoon { retry_after } => SyncRequestDto {
            accepted: false,
            // Hacia arriba: «0 segundos» invitaría a repetir enseguida.
            retry_after_secs: u32::try_from(retry_after.as_millis().div_ceil(1000))
                .unwrap_or(u32::MAX),
        },
    })
}

#[tauri::command]
pub async fn get_sync_activity(session: App<'_>) -> Answer<SyncActivityDto> {
    let activity = session.sync_activity().await?;
    Ok(SyncActivityDto {
        syncing: activity.syncing,
        refreshing: activity.refreshing,
        done: activity.done,
        total: activity.total,
    })
}

#[tauri::command]
pub async fn open_link(desktop: Preferences<'_>, session: App<'_>, url: String) -> Answer<()> {
    // Lo excluido tampoco se abre: se comprueba con las reglas de ahora.
    check_link(&desktop.config, &url)?;
    Ok(session.open_link(&url)?)
}

/// Con `labels.toml` ilegible no se abre nada que sea de un propietario.
fn check_link(config: &LocalConfig, url: &str) -> Result<(), ErrorCodeDto> {
    // La forma y el tamaño los juzga `Session::open_link`.
    let Ok(url) = GitHubUrl::parse(url) else {
        return Ok(());
    };
    let Some((owner, repo)) = url.scope().map_err(|_| ErrorCodeDto::InvalidLink)? else {
        return Ok(());
    };
    let rules = config.load_labels().map_err(|_| ErrorCodeDto::Config)?;
    let excluded = match repo {
        Some(repo) => rules.is_excluded(owner, repo),
        None => rules.is_owner_excluded(owner),
    };
    (!excluded).then_some(()).ok_or(ErrorCodeDto::LinkExcluded)
}

/// El núcleo para las órdenes del asistente y la nota, cuyos errores tienen códigos propios además de los comunes.
async fn core(session: &Session) -> Result<Arc<dyn Backend>, FeatureErrorDto> {
    let running = session
        .running()
        .await
        .map_err(|code| FeatureErrorDto { code: code.into() })?;
    Ok(Arc::clone(&running.backend))
}

fn failed(code: FeatureCodeDto) -> FeatureErrorDto {
    FeatureErrorDto { code }
}

type AiAnswer<T> = Result<T, FeatureErrorDto>;

#[tauri::command]
pub async fn get_assistant(session: App<'_>) -> AiAnswer<AssistantDto> {
    core(&session).await?.assistant().await.map_err(failed)
}

#[tauri::command]
pub async fn set_ai_key(session: App<'_>, key: Token, origin: String) -> AiAnswer<()> {
    core(&session)
        .await?
        .set_ai_key(key.0, origin)
        .await
        .map_err(failed)
}

#[tauri::command]
pub async fn delete_ai_key(session: App<'_>) -> AiAnswer<()> {
    core(&session).await?.delete_ai_key().await.map_err(failed)
}

#[tauri::command]
pub async fn list_ai_models(session: App<'_>) -> AiAnswer<Vec<AiModelDto>> {
    core(&session).await?.ai_models().await.map_err(failed)
}

#[tauri::command]
pub async fn get_ai_sharing(session: App<'_>) -> AiAnswer<Vec<RepoSharingDto>> {
    core(&session).await?.ai_sharing().await.map_err(failed)
}

#[tauri::command]
pub async fn set_ai_included(session: App<'_>, repo_id: String, included: bool) -> AiAnswer<()> {
    let repo = RepoId(parse_id(&repo_id).map_err(|code| failed(code.into()))?);
    let core = core(&session).await?;
    core.set_ai_included(repo, included).await.map_err(failed)
}

#[tauri::command]
pub async fn prepare_ai(
    session: App<'_>,
    subject: AiSubjectDto,
    question: Option<String>,
    follow_up: bool,
) -> AiAnswer<AiPreviewDto> {
    let core = core(&session).await?;
    core.prepare_ai(subject, question, follow_up)
        .await
        .map_err(failed)
}

#[tauri::command]
pub async fn send_ai(
    session: App<'_>,
    id: u32,
    accepted: bool,
    on_update: Channel<AiUpdateDto>,
) -> AiAnswer<()> {
    let core = core(&session).await?;
    let send = Box::new(move |update| on_update.send(update).is_ok());
    core.send_ai(id, accepted, send).await.map_err(failed)
}

#[tauri::command]
pub async fn stop_ai(session: App<'_>) -> AiAnswer<()> {
    core(&session).await?.stop_ai();
    Ok(())
}

#[tauri::command]
pub async fn reset_ai(session: App<'_>) -> AiAnswer<()> {
    core(&session).await?.reset_ai();
    Ok(())
}

#[tauri::command]
pub async fn get_note_settings(session: App<'_>) -> AiAnswer<NoteSettingsDto> {
    core(&session).await?.note_settings().await.map_err(failed)
}

#[tauri::command]
pub async fn write_note(session: App<'_>) -> AiAnswer<WrittenNoteDto> {
    core(&session).await?.write_note().await.map_err(failed)
}

#[tauri::command]
pub async fn get_github_app(session: App<'_>) -> AiAnswer<GitHubAppDto> {
    core(&session).await?.github_app().await.map_err(failed)
}

#[tauri::command]
pub async fn start_github_login(session: App<'_>) -> AiAnswer<DeviceCodeDto> {
    core(&session).await?.start_login().await.map_err(failed)
}

#[tauri::command]
pub async fn wait_github_login(session: App<'_>) -> AiAnswer<()> {
    let core = core(&session).await?;
    core.wait_login().await.map_err(failed)?;
    session.changed();
    Ok(())
}

#[tauri::command]
pub async fn cancel_github_login(session: App<'_>) -> AiAnswer<()> {
    core(&session).await?.cancel_login();
    Ok(())
}

#[tauri::command]
pub async fn list_github_installations(session: App<'_>) -> AiAnswer<Vec<GitHubInstallationDto>> {
    core(&session).await?.installations().await.map_err(failed)
}

#[tauri::command]
pub async fn connect_with_github(session: App<'_>, owner: String) -> AiAnswer<ConnectedAccountDto> {
    session.connect_with_github(&owner).await.map_err(failed)
}

#[tauri::command]
pub async fn sign_out_github(session: App<'_>) -> AiAnswer<()> {
    core(&session)
        .await?
        .sign_out_github()
        .await
        .map_err(failed)?;
    session.changed();
    Ok(())
}

/// Los ajustes tocan el disco: fuera del `runtime` y del hilo principal.
async fn on_disk(
    desktop: &Arc<Desktop>,
    work: impl FnOnce(&Desktop) -> Result<(), ErrorCodeDto> + Send + 'static,
) -> Answer<SettingsDto> {
    let desktop = Arc::clone(desktop);
    let done = tauri::async_runtime::spawn_blocking(move || {
        work(&desktop)?;
        Ok::<_, ErrorCodeDto>(desktop.settings())
    });
    Ok(done.await.map_err(|_| ErrorCodeDto::Internal)??)
}

#[tauri::command]
pub async fn get_settings(desktop: Preferences<'_>) -> Answer<SettingsDto> {
    on_disk(desktop.inner(), |_| Ok(())).await
}

#[tauri::command]
pub async fn set_preference(
    desktop: Preferences<'_>,
    session: App<'_>,
    change: PreferenceChangeDto,
) -> Answer<SettingsDto> {
    let settings = on_disk(desktop.inner(), |desktop| desktop.set_preference(change)).await?;
    // La bandeja cambia de idioma con esto.
    session.changed();
    Ok(settings)
}

#[tauri::command]
pub async fn reset_preferences(desktop: Preferences<'_>, session: App<'_>) -> Answer<SettingsDto> {
    let settings = on_disk(desktop.inner(), Desktop::reset_preferences).await?;
    session.changed();
    Ok(settings)
}

#[tauri::command]
pub async fn set_autostart(
    desktop: Preferences<'_>,
    enabled: bool,
    hidden: bool,
) -> Answer<SettingsDto> {
    on_disk(desktop.inner(), move |desktop| {
        desktop.set_autostart(enabled, hidden)
    })
    .await
}

#[tauri::command]
pub async fn list_fonts(desktop: Preferences<'_>) -> Answer<FontsDto> {
    let list = desktop.fonts();
    let found = tokio::time::timeout(FONTS, tokio::task::spawn_blocking(list))
        .await
        .map_err(|_| ErrorCodeDto::Internal)?
        .map_err(|_| ErrorCodeDto::Internal)?;
    Ok(fonts_dto(found))
}

#[tauri::command]
pub async fn get_audit(session: App<'_>) -> Answer<AuditReportDto> {
    Ok(session.running().await?.backend.audit_report().await?)
}

/// Pide una lectura ahora; el resultado llega con los avisos de datos nuevos.
#[tauri::command]
pub async fn run_audit(session: App<'_>) -> Answer<()> {
    session.running().await?.backend.run_audit();
    session.changed();
    Ok(())
}

#[tauri::command]
pub async fn set_audit_rule(
    session: App<'_>,
    rule: AuditRuleDto,
    level: RuleLevelDto,
) -> Answer<()> {
    let backend = Arc::clone(&session.running().await?.backend);
    backend.set_audit_rule(rule.into(), level.into()).await?;
    session.changed();
    Ok(())
}

#[tauri::command]
pub async fn get_calendar(session: App<'_>) -> Answer<CalendarDto> {
    Ok(session.running().await?.backend.calendar().await?)
}

#[tauri::command]
pub async fn save_expiration(session: App<'_>, entry: ExpirationDraftDto) -> Answer<u32> {
    let id = session
        .running()
        .await?
        .backend
        .save_expiration(entry)
        .await?;
    session.changed();
    Ok(id)
}

#[tauri::command]
pub async fn delete_expiration(session: App<'_>, id: u32) -> Answer<()> {
    session
        .running()
        .await?
        .backend
        .delete_expiration(id)
        .await?;
    session.changed();
    Ok(())
}

#[tauri::command]
pub async fn export_calendar(session: App<'_>, path: String) -> Answer<CalendarExportDto> {
    Ok(session
        .running()
        .await?
        .backend
        .export_calendar(path)
        .await?)
}

#[tauri::command]
pub async fn get_inventory(session: App<'_>) -> Answer<InventoryDto> {
    Ok(session.running().await?.backend.inventory().await?)
}

#[tauri::command]
pub async fn set_repo_kept(session: App<'_>, repo: String, kept: bool) -> Answer<()> {
    let repo = RepoId(parse_id(&repo)?);
    session
        .running()
        .await?
        .backend
        .set_repo_kept(repo, kept)
        .await?;
    session.changed();
    Ok(())
}

#[tauri::command]
pub async fn set_inventory_months(session: App<'_>, months: u16) -> Answer<()> {
    session
        .running()
        .await?
        .backend
        .set_inventory_months(months)
        .await?;
    session.changed();
    Ok(())
}
