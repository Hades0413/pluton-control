//! Órdenes Tauri, finas: cada una nueva va en [`handler`], `build.rs` y la capability.

use std::sync::Arc;
use std::time::Duration;

use pluton_adapters::{BuildInfo, LabelsEdit};
use pluton_application::{GetAppInfo, SecretString, StepRef};
use pluton_contract::{
    AccountsReportDto, AppInfoDto, AppStatusDto, CiReportDto, CommandErrorDto, ConnectedAccountDto,
    DataStatusDto, DependencyAlertDetailDto, ErrorCodeDto, FontsDto, LabelDto, PostponeDto,
    PreferenceChangeDto, PullRequestDetailDto, RemovedAccountDto, ReposReportDto, RunUpdateDto,
    ScopeDto, SecretAlertDetailDto, SecretCodeDto, SettingsDto, StepLogDto, TodayReportDto,
    UpdateStatusDto,
};
use pluton_domain::account::is_owner_name;
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::labels::Scope;
use serde::{Deserialize, Deserializer};
use tauri::ipc::{Channel, Invoke};
use tauri::{Runtime, State};

use crate::session::{Session, parse_id};
use crate::settings::{Desktop, fonts_dto};

type Answer<T> = Result<T, CommandErrorDto>;
type App<'a> = State<'a, Arc<Session>>;
type Preferences<'a> = State<'a, Arc<Desktop>>;

/// El nombre de repositorio más largo que admite GitHub.
const MAX_REPO_NAME: usize = 100;
/// Si `fc-list` tarda más, la lista se queda vacía.
const FONTS: Duration = Duration::from_secs(5);

/// La única lista de órdenes que atiende la aplicación.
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
        check_update,
        postpone_items,
        restore_items,
        set_exclusion,
        set_labels,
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
pub async fn sync_now(session: App<'_>) -> Answer<()> {
    Ok(session.sync_now().await?)
}

#[tauri::command]
pub async fn open_link(session: App<'_>, url: String) -> Answer<()> {
    Ok(session.open_link(&url)?)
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
