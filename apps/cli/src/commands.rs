//! Cada orden: sincronizar si hace falta, pedir los datos a los casos de uso y escribirlos.

use std::collections::HashSet;
use std::future::Future;
use std::io::{ErrorKind, Write};
use std::pin::pin;
use std::time::Duration;

use pluton_application::ports::{
    AlertSource, CachedJobs, CiSource, Clock, ConfigRepository, DataRepository, DeploymentSource,
    FetchError, IdentityProvider, PullRequestSource, RepoSource, SecretError, SecretStore,
};
use pluton_application::{
    AppError, ConnectAccount, Context, DisconnectAccount, GetDataStatus, GetRunDetail,
    GetTodayInbox, ListAccounts, ListDeployments, ListRepoHealth, PassOutcome, RefreshStep,
    Scheduler, SyncData, WatchCi, WatchedRun,
};
use pluton_contract::{
    AccountDto, AccountsReportDto, CiReportDto, CiRunDto, ConnectedAccountDto, DataStatusDto,
    RemovedAccountDto, RepoDeploymentsDto, RepoDto, RepoReportDto, ReposReportDto, RunDto,
    TodayDto, TodayReportDto,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, TokenIssue};
use pluton_domain::ci::RunStatus;
use pluton_domain::sync::{Resource, SyncError, SyncState};
use pluton_domain::time::Timestamp;
use serde::Serialize;
use tokio::runtime::Runtime;

use crate::args::{AccountCommand, Cli, Command, looks_like_token};
use crate::input::{Input, InputError};
use crate::text::{clean, escape_json};
use crate::{exit, render};

const REPO_VIEW: [Resource; 5] = [
    Resource::Repos,
    Resource::DependabotAlerts,
    Resource::SecretAlerts,
    Resource::PullRequests,
    Resource::Runs,
];
const CI_VIEW: [Resource; 3] = [Resource::Repos, Resource::Runs, Resource::Deployments];
/// Ejecuciones en marcha de las que `pluton ci` pide los trabajos como mucho: una petición cada una.
const MAX_RUNNING_DETAILS: usize = 10;
const MAX_AGE: Duration = Duration::from_secs(render::STALE_SECS.unsigned_abs());

/// Los adaptadores con los que se monta la CLI; en las pruebas, falsos.
pub struct App<'a, G, S, D, C, K> {
    pub github: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
}

pub struct Streams<'a> {
    /// Solo datos.
    pub out: &'a mut dyn Write,
    /// Avisos, progreso y preguntas.
    pub err: &'a mut dyn Write,
}

impl Streams<'_> {
    /// Si la salida de error está cerrada no hay a quién avisar.
    fn note(&mut self, message: &str) {
        writeln!(self.err, "{message}").ok();
    }

    /// Una tubería cerrada (`| head`) no es un fallo.
    fn data(&mut self, text: &str, code: u8) -> u8 {
        let written = self
            .out
            .write_all(text.as_bytes())
            .and_then(|()| self.out.flush());
        match written {
            Err(error) if error.kind() != ErrorKind::BrokenPipe => {
                self.note(&format!("No se pudo escribir la salida: {}.", error.kind()));
                exit::FAILURE
            }
            _ => code,
        }
    }

    fn report<T: Serialize>(
        &mut self,
        json: bool,
        report: &T,
        text: impl FnOnce(&T) -> String,
        code: u8,
    ) -> u8 {
        if !json {
            return self.data(&text(report), code);
        }
        let Ok(serialized) = serde_json::to_string(report) else {
            self.note("No se pudo generar el JSON.");
            return exit::FAILURE;
        };
        let mut line = escape_json(&serialized);
        line.push('\n');
        self.data(&line, code)
    }

    fn fail(&mut self, error: AppError) -> u8 {
        let (message, code) = describe(error);
        self.note(message);
        code
    }
}

/// Mensaje accionable y código de salida de cada error. Ninguno lleva datos de la petición.
fn describe(error: AppError) -> (&'static str, u8) {
    match error {
        AppError::Secret(SecretError::Locked) => (
            "El llavero está bloqueado: desbloquéalo y repite la orden.",
            exit::ACCESS,
        ),
        AppError::Secret(SecretError::Unavailable) => (
            "No hay llavero disponible (Secret Service): comprueba que GNOME Keyring o KeePassXC está en marcha.",
            exit::ACCESS,
        ),
        AppError::Source(FetchError::Failed(SyncError::Unauthorized)) => (
            "GitHub rechaza el token: no es válido o ha caducado.",
            exit::ACCESS,
        ),
        AppError::Source(FetchError::NoPermission) => (
            "El token no tiene permiso para leer ese propietario.",
            exit::ACCESS,
        ),
        AppError::Source(FetchError::Unavailable) => {
            ("GitHub no encuentra ese propietario.", exit::FAILURE)
        }
        AppError::Source(FetchError::Failed(SyncError::Network)) => (
            "No se pudo conectar con GitHub: revisa la red.",
            exit::FAILURE,
        ),
        AppError::Source(FetchError::Failed(SyncError::RateLimited)) => (
            "GitHub ha limitado las peticiones: espera unos minutos.",
            exit::FAILURE,
        ),
        AppError::Source(FetchError::Failed(_)) => (
            "GitHub respondió con un error: vuelve a intentarlo.",
            exit::FAILURE,
        ),
        AppError::Data(_) => (
            "Falló la caché local (¿disco lleno o permisos?).",
            exit::FAILURE,
        ),
        AppError::Config(_) => (
            "No se puede usar la configuración: labels.toml todavía no está soportado y, para no consultar lo que \
             excluye, no se sigue mientras exista. Muévelo a otro sitio.",
            exit::FAILURE,
        ),
        AppError::OwnerExcluded => (
            "Ese propietario está en la lista de exclusión.",
            exit::FAILURE,
        ),
        AppError::MissingToken => (
            "No hay token guardado para esa cuenta: vuelve a añadirla.",
            exit::ACCESS,
        ),
        AppError::AccountRequired | AppError::AccountNotFound | AppError::NotFound => {
            ("No se ha encontrado.", exit::FAILURE)
        }
    }
}

/// Ejecuta una orden y devuelve el código de salida. `interrupt` acaba cuando se pide parar; solo se espera mientras
/// se habla con GitHub.
pub fn run<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    cli: &Cli,
    runtime: &Runtime,
    input: &mut dyn Input,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()>,
{
    let ctx = Context::local();
    match &cli.command {
        None | Some(Command::Today) => view(app, cli, View::Today, runtime, streams, interrupt),
        Some(Command::Repos) => view(app, cli, View::Repos, runtime, streams, interrupt),
        Some(Command::Ci) => view(app, cli, View::Ci, runtime, streams, interrupt),
        Some(Command::Account(AccountCommand::List)) => {
            runtime.block_on(list(app, cli.json, &ctx, streams))
        }
        Some(Command::Account(AccountCommand::Add { owner })) => {
            add(app, cli, owner, runtime, input, streams, interrupt)
        }
        Some(Command::Account(AccountCommand::Remove { owner, yes })) => {
            remove(app, cli.json, owner, *yes, runtime, input, streams)
        }
    }
}

/// `None` si se interrumpió.
async fn unless_interrupted<T>(
    work: impl Future<Output = T>,
    interrupt: impl Future<Output = ()>,
) -> Option<T> {
    let mut work = pin!(work);
    let mut interrupt = pin!(interrupt);
    tokio::select! {
        biased;
        () = &mut interrupt => None,
        done = &mut work => Some(done),
    }
}

#[derive(Clone, Copy)]
enum View {
    Today,
    Repos,
    Ci,
}

fn view<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    cli: &Cli,
    view: View,
    runtime: &Runtime,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()>,
{
    let ctx = Context::local();
    let mut keyring = None;
    if !cli.offline {
        let work = async {
            let keyring = refresh(app, &ctx, streams).await?;
            // Con el llavero fallando no se le vuelve a pedir nada.
            if matches!(view, View::Ci) && keyring.is_none() {
                return running_details(app, &ctx, streams).await;
            }
            Ok(keyring)
        };
        let refreshed = runtime.block_on(async { unless_interrupted(work, interrupt()).await });
        match refreshed {
            None => {
                streams.note("Interrumpido: lo ya descargado queda en la caché.");
                return exit::INTERRUPTED;
            }
            Some(Err(error)) => return streams.fail(error),
            Some(Ok(found)) => keyring = found,
        }
    }
    let shown = runtime.block_on(show(app, cli.json, view, keyring, &ctx, streams));
    shown.unwrap_or_else(|error| streams.fail(error))
}

/// Pide lo vencido, pasada a pasada. Los fallos de las fuentes quedan en la caché y se avisan después.
async fn refresh<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    ctx: &Context,
    streams: &mut Streams<'_>,
) -> Result<Option<SecretError>, AppError>
where
    G: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let sync = SyncData {
        identity: app.github,
        github: app.github,
        secrets: app.secrets,
        data: app.data,
        config: app.config,
        clock: app.clock,
    };
    let mut scheduler = Scheduler::new(sync, ctx.clone());
    scheduler.resume().await?;
    let mut keyring = None;
    while let Some(RefreshStep {
        outcome,
        requested,
        remaining,
    }) = scheduler.refresh_step().await
    {
        match outcome {
            PassOutcome::Done(report) => keyring = keyring.or(report.keyring),
            PassOutcome::Failed(error) => return Err(error),
            PassOutcome::TimedOut => {
                streams.note("Una pasada de sincronización tardó demasiado y se cortó.");
            }
        }
        if requested == 0 {
            streams.note("Sincronizando: cuentas y repositorios…");
        } else {
            streams.note(&format!(
                "Sincronizando: {requested} datos pedidos, quedan {remaining}."
            ));
        }
    }
    Ok(keyring)
}

/// Las ejecuciones en caché, sin pedir nada: ni red ni llavero.
async fn cached_runs<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    ctx: &Context,
) -> Result<Vec<WatchedRun>, AppError>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    // Sin repositorios que pedir solo lee la caché.
    let snapshot = WatchCi {
        ci: app.github,
        secrets: app.secrets,
        data: app.data,
        config: app.config,
        clock: app.clock,
    }
    .execute(ctx, Some(&[]))
    .await?;
    Ok(snapshot.runs)
}

/// Trabajos y pasos de lo que está en marcha, que la sincronización no pide: dónde corre y por qué paso va. Solo
/// quedan en la caché; si algo falla se avisa y se muestra lo que hubiera.
async fn running_details<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    ctx: &Context,
    streams: &mut Streams<'_>,
) -> Result<Option<SecretError>, AppError>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let mut running = cached_runs(app, ctx).await?;
    running.retain(|watched| watched.run.status == RunStatus::InProgress);
    if running.len() > MAX_RUNNING_DETAILS {
        streams.note(&format!(
            "Hay {} ejecuciones en marcha: se piden los trabajos de las {MAX_RUNNING_DETAILS} más recientes.",
            running.len()
        ));
    }
    let detail = GetRunDetail {
        ci: app.github,
        secrets: app.secrets,
        data: app.data,
        config: app.config,
        clock: app.clock,
    };
    let mut warned = false;
    for watched in running.into_iter().take(MAX_RUNNING_DETAILS) {
        let error = detail
            .execute(ctx, watched.repo.id, watched.run.id)
            .await?
            .refresh_error;
        match error {
            None => {}
            Some(AppError::Secret(error)) => return Ok(Some(error)),
            Some(error) => {
                if !warned {
                    streams.note(&format!(
                        "No se pudieron actualizar los trabajos de alguna ejecución en marcha: {}",
                        describe(error).0
                    ));
                    warned = true;
                }
                // Sin red o limitados, las demás fallarían igual.
                if matches!(
                    error,
                    AppError::Source(FetchError::Failed(
                        SyncError::Network | SyncError::RateLimited
                    ))
                ) {
                    break;
                }
            }
        }
    }
    Ok(None)
}

async fn show<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    json: bool,
    view: View,
    keyring: Option<SecretError>,
    ctx: &Context,
    streams: &mut Streams<'_>,
) -> Result<u8, AppError>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let resources: &[Resource] = match view {
        View::Today => &Resource::ALL,
        View::Repos => &REPO_VIEW,
        View::Ci => &CI_VIEW,
    };
    let status = GetDataStatus {
        data: app.data,
        config: app.config,
    }
    .execute(ctx, resources)
    .await?;
    let now = app.clock.now();
    let data = DataStatusDto {
        generated_at: now.0,
        updated_at: status.updated_at().map(|at| at.0),
        complete: status.is_complete(),
        pending_repos: u32::try_from(status.pending_repos).unwrap_or(u32::MAX),
        sources: status.sources.iter().copied().map(Into::into).collect(),
    };

    // Los avisos van antes que los datos: con `| head` se ven igual.
    for warning in warnings(&status.accounts, &status.sources, keyring, now) {
        streams.note(&warning);
    }
    if status.pending_repos > 0 {
        streams.note(&format!(
            "Faltan datos de {} repositorios.",
            status.pending_repos
        ));
    }
    if status.accounts.is_empty() {
        streams.note("No hay cuentas conectadas. Añade una con: pluton account add <propietario>");
    }

    let denied = keyring.is_some()
        || status.sources.iter().any(|source| {
            !source.last_attempt_succeeded()
                && source.last_error.is_some_and(|failure| {
                    matches!(failure.error, SyncError::Unauthorized | SyncError::Keyring)
                })
        });
    let code = if denied {
        exit::ACCESS
    } else if data.complete {
        exit::OK
    } else {
        exit::INCOMPLETE
    };

    match view {
        View::Today => {
            let report = today_report(app, ctx, now, data).await?;
            Ok(streams.report(json, &report, render::today, code))
        }
        View::Repos => {
            let report = repos_report(app, ctx, data).await?;
            Ok(streams.report(json, &report, render::repos, code))
        }
        View::Ci => {
            let report = ci_report(app, ctx, now, data).await?;
            Ok(streams.report(json, &report, render::ci, code))
        }
    }
}

async fn today_report<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    ctx: &Context,
    now: Timestamp,
    data: DataStatusDto,
) -> Result<TodayReportDto, AppError>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let inbox = GetTodayInbox {
        data: app.data,
        config: app.config,
        clock: app.clock,
    }
    .execute(ctx, MAX_AGE)
    .await?;
    let today = TodayDto::new(inbox.items, &inbox.sources, now, MAX_AGE);
    Ok(TodayReportDto::new(today, data))
}

async fn repos_report<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    ctx: &Context,
    data: DataStatusDto,
) -> Result<ReposReportDto, AppError>
where
    D: DataRepository,
    C: ConfigRepository,
{
    let rules = app.config.label_rules(ctx).await?;
    let repos = ListRepoHealth {
        data: app.data,
        config: app.config,
    }
    .execute(ctx)
    .await?
    .into_iter()
    .map(|overview| RepoReportDto {
        repo: RepoDto::new(overview.repo, &rules),
        health: overview.health.into(),
    })
    .collect();
    Ok(ReposReportDto { repos, data })
}

async fn ci_report<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    ctx: &Context,
    now: Timestamp,
    data: DataStatusDto,
) -> Result<CiReportDto, AppError>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let mut latest = HashSet::new();
    let shown = cached_runs(app, ctx)
        .await?
        .into_iter()
        // Vienen de la más reciente a la más antigua: la primera de cada flujo es la última.
        .filter(|watched| {
            let newest = latest.insert((watched.repo.id, watched.run.workflow.clone()));
            newest || !matches!(watched.run.status, RunStatus::Completed(_))
        });
    let mut runs = Vec::new();
    for watched in shown {
        let jobs = if watched.run.status == RunStatus::InProgress {
            app.data.jobs(ctx, watched.run.id).await?
        } else {
            CachedJobs::default()
        };
        runs.push(CiRunDto {
            repo: (&watched.repo).into(),
            run: RunDto::new(watched.run, watched.estimate, watched.updated_at, now),
            jobs: jobs.jobs.into_iter().map(Into::into).collect(),
            jobs_updated_at: jobs.updated_at.map(|at| at.0),
        });
    }
    let deployments = ListDeployments {
        data: app.data,
        config: app.config,
    }
    .execute(ctx)
    .await?
    .into_iter()
    .map(|found| {
        RepoDeploymentsDto::new((&found.repo).into(), found.environments, found.updated_at)
    })
    .collect();
    Ok(CiReportDto {
        runs,
        deployments,
        data,
    })
}

/// Lo que hay que hacer para que los datos vuelvan a estar completos.
fn warnings(
    accounts: &[Account],
    sources: &[SyncState],
    keyring: Option<SecretError>,
    now: Timestamp,
) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(error) = keyring {
        found.push(describe(error.into()).0.to_owned());
        found.push("Se muestran los datos de la caché.".to_owned());
    }
    for account in accounts {
        let owner = clean(&account.owner);
        match account.access {
            AccessState::Granted => {}
            AccessState::PendingApproval => found.push(format!(
                "{owner}: el token está pendiente de aprobación y solo se ve lo público; pide a un administrador de \
                 la organización que lo apruebe."
            )),
            AccessState::Unauthorized => found.push(format!(
                "{owner}: el token no vale o ha caducado. Crea otro y ejecuta: pluton account add {owner}"
            )),
            AccessState::KeyringLocked => found.push(format!(
                "{owner}: no se pudo leer su token porque el llavero estaba bloqueado."
            )),
        }
        if let Some(issue @ TokenIssue::Expiring { .. }) = account.token_issue(now) {
            let text = render::token_issue(issue.into(), now.0);
            found.push(format!("{owner}: el token {text}."));
        }
        let failed = |wanted: &dyn Fn(SyncError) -> bool| -> Vec<Resource> {
            sources
                .iter()
                .filter(|source| source.account_id == account.id)
                .filter(|source| !source.last_attempt_succeeded())
                .filter(|source| {
                    source
                        .last_error
                        .is_some_and(|failure| wanted(failure.error))
                })
                .map(|source| source.resource)
                .collect()
        };
        let forbidden = failed(&|error| error == SyncError::Forbidden);
        if !forbidden.is_empty() {
            let permissions: Vec<&str> = forbidden
                .into_iter()
                .map(|resource| render::permission(resource.into()))
                .collect();
            found.push(format!(
                "{owner}: al token le falta permiso de lectura en: {}.",
                permissions.join(", ")
            ));
        }
        let other = failed(&|error| {
            matches!(
                error,
                SyncError::Network
                    | SyncError::RateLimited
                    | SyncError::Server
                    | SyncError::InvalidResponse
            )
        });
        if !other.is_empty() {
            let names: Vec<&str> = other
                .into_iter()
                .map(|resource| render::resource(resource.into()))
                .collect();
            found.push(format!(
                "{owner}: no se pudo actualizar {} (red, límite o error de GitHub).",
                names.join(", ")
            ));
        }
    }
    found
}

async fn list<G, S, D: DataRepository, C, K: Clock>(
    app: &App<'_, G, S, D, C, K>,
    json: bool,
    ctx: &Context,
    streams: &mut Streams<'_>,
) -> u8 {
    let accounts = match (ListAccounts { data: app.data }).execute(ctx).await {
        Ok(accounts) => accounts,
        Err(error) => return streams.fail(error),
    };
    if accounts.is_empty() {
        streams.note("No hay cuentas conectadas. Añade una con: pluton account add <propietario>");
    }
    let report = AccountsReportDto {
        accounts: accounts.into_iter().map(AccountDto::from).collect(),
    };
    let now = app.clock.now().0;
    streams.report(
        json,
        &report,
        |report| render::accounts(&report.accounts, now),
        exit::OK,
    )
}

/// GitHub solo admite letras, cifras y guiones; los usuarios gestionados por empresa, además, `_`.
fn is_owner(owner: &str) -> bool {
    !looks_like_token(owner)
        && (1..=39).contains(&owner.len())
        && owner
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn add<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    cli: &Cli,
    owner: &str,
    runtime: &Runtime,
    input: &mut dyn Input,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()>,
{
    // No se repite lo escrito: podría ser un token puesto donde no toca.
    if !is_owner(owner) {
        streams.note(
            "Ese no es un nombre de propietario de GitHub. Si has escrito el token en la orden, revócalo: queda en el \
             historial de la terminal.",
        );
        return exit::USAGE;
    }
    if cli.offline {
        streams.note("Conectar una cuenta necesita red: quita --offline.");
        return exit::USAGE;
    }
    let token = match input.token(streams.err) {
        Ok(token) => token,
        Err(error) => {
            let (message, code) = match error {
                InputError::Cancelled => ("Cancelado.", exit::INTERRUPTED),
                InputError::Empty => ("No se ha recibido ningún token.", exit::USAGE),
                InputError::Invalid => (
                    "Lo recibido no es un token: debe ser una sola palabra de hasta 255 caracteres.",
                    exit::USAGE,
                ),
                InputError::Unreadable => ("No se pudo leer el token.", exit::FAILURE),
            };
            streams.note(message);
            return code;
        }
    };
    let ctx = Context::local();
    let use_case = ConnectAccount {
        identity: app.github,
        secrets: app.secrets,
        data: app.data,
        config: app.config,
    };
    let connected = runtime.block_on(async {
        unless_interrupted(use_case.execute(&ctx, owner, token), interrupt()).await
    });
    let connected = match connected {
        None => {
            streams.note("Interrumpido. Comprueba el resultado con: pluton account list");
            return exit::INTERRUPTED;
        }
        Some(Err(error)) => return streams.fail(error),
        Some(Ok(connected)) => connected,
    };

    let now = app.clock.now();
    let missing: Vec<&str> = Resource::ALL
        .into_iter()
        .filter(|resource| !connected.readable.contains(resource))
        .map(|resource| render::permission(resource.into()))
        .collect();
    if !missing.is_empty() {
        streams.note(&format!(
            "No se ha podido comprobar la lectura de: {}. Puede que los repositorios consultados no usen esa función. Si \
             luego ves «sin permiso», añade el permiso (solo lectura) al token.",
            missing.join(", ")
        ));
    }
    for warning in warnings(std::slice::from_ref(&connected.account), &[], None, now) {
        streams.note(&warning);
    }
    let report = ConnectedAccountDto {
        account: connected.account.into(),
        readable: connected.readable.into_iter().map(Into::into).collect(),
    };
    streams.report(
        cli.json,
        &report,
        |report| render::connected(report, now.0),
        exit::OK,
    )
}

fn remove<G, S: SecretStore, D: DataRepository, C, K>(
    app: &App<'_, G, S, D, C, K>,
    json: bool,
    owner: &str,
    yes: bool,
    runtime: &Runtime,
    input: &mut dyn Input,
    streams: &mut Streams<'_>,
) -> u8 {
    let ctx = Context::local();
    let accounts = match runtime.block_on(ListAccounts { data: app.data }.execute(&ctx)) {
        Ok(accounts) => accounts,
        Err(error) => return streams.fail(error),
    };
    let Some(account) = accounts
        .into_iter()
        .find(|account| account.owner.eq_ignore_ascii_case(owner))
    else {
        streams.note("No hay ninguna cuenta con ese propietario. Mira: pluton account list");
        return exit::FAILURE;
    };
    let name = clean(&account.owner);
    if !yes {
        if !input.is_terminal() {
            streams.note("Para desconectar sin terminal añade --yes.");
            return exit::USAGE;
        }
        write!(
            streams.err,
            "¿Desconectar {name}? Se borran su token y sus datos. [s/N] "
        )
        .and_then(|()| streams.err.flush())
        .ok();
        if !input.confirm() {
            streams.note("No se ha borrado nada.");
            return exit::FAILURE;
        }
    }
    let ctx = ctx.for_account(account.id);
    let use_case = DisconnectAccount {
        secrets: app.secrets,
        data: app.data,
    };
    if let Err(error) = runtime.block_on(use_case.execute(&ctx)) {
        return streams.fail(error);
    }
    let report = RemovedAccountDto {
        owner: account.owner,
    };
    streams.report(
        json,
        &report,
        |_| format!("Cuenta {name} desconectada.\n"),
        exit::OK,
    )
}
