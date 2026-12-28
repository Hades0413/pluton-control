//! Órdenes Tauri, finas: cada una nueva va en [`handler`], `build.rs` y la capability.

use std::sync::Arc;

use pluton_adapters::BuildInfo;
use pluton_application::{GetAppInfo, SecretString, StepRef};
use pluton_contract::{
    AccountsReportDto, AppInfoDto, AppStatusDto, CiReportDto, CommandErrorDto, ConnectedAccountDto,
    DataStatusDto, RemovedAccountDto, ReposReportDto, RunUpdateDto, StepLogDto, TodayReportDto,
};
use pluton_domain::id::{JobId, RepoId, RunId};
use serde::{Deserialize, Deserializer};
use tauri::ipc::{Channel, Invoke};
use tauri::{Runtime, State};

use crate::session::{Session, parse_id};

type Answer<T> = Result<T, CommandErrorDto>;
type App<'a> = State<'a, Arc<Session>>;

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
