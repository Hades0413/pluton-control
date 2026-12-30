//! `pluton account github` y `pluton account add <propietario> --github`.

use std::fmt::Write as _;
use std::future::Future;

use pluton_adapters::{BUILT_CLIENT_ID, DeviceFlow, LocalState};
use pluton_application::ports::{
    Clock, ConfigRepository, DataRepository, FetchError, IdentityProvider, InstallationSource,
    RepoSource, SecretStore,
};
use pluton_application::{
    AppError, AuthError, Context, DeviceAuthorizer, GitHubApp, LoginError, SessionState,
};
use pluton_contract::{ConnectedAccountDto, GitHubInstallationDto};
use pluton_domain::account::is_owner_name;
use pluton_domain::sync::SyncError;
use tokio::runtime::Runtime;

use crate::args::Cli;
use crate::assistant::Extra;
use crate::commands::{App, Streams};
use crate::text::clean;
use crate::{exit, render};

type UseCase<'a, G, S, D, C, K> = GitHubApp<'a, G, S, D, C, DeviceFlow, K, LocalState>;

fn use_case<'a, G, S, D, C, K>(
    app: &App<'a, G, S, D, C, K>,
    extra: &Extra<'a>,
) -> UseCase<'a, G, S, D, C, K> {
    GitHubApp {
        identity: app.github,
        secrets: app.secrets,
        data: app.data,
        config: app.config,
        authorizer: extra.device,
        clock: app.clock,
        lock: app.state,
    }
}

fn failed(streams: &mut Streams<'_>, error: LoginError) -> u8 {
    let (message, code) = match error {
        LoginError::App(error) => return streams.fail(error),
        LoginError::Auth(AuthError::Network) => ("No se pudo conectar con GitHub.", exit::FAILURE),
        LoginError::Auth(AuthError::InvalidResponse) => {
            ("Respuesta inesperada de GitHub.", exit::FAILURE)
        }
        LoginError::Auth(AuthError::Rejected | AuthError::Revoked) => (
            "GitHub rechaza la aplicación: revisa el client ID y que tenga activado el «Device Flow».",
            exit::ACCESS,
        ),
        LoginError::Expired => ("El código ha caducado: repite la orden.", exit::FAILURE),
        LoginError::Denied => ("No se ha autorizado.", exit::ACCESS),
        LoginError::Cancelled => ("Cancelado.", exit::INTERRUPTED),
    };
    streams.note(message);
    code
}

fn installation_lines(found: &[GitHubInstallationDto]) -> String {
    if found.is_empty() {
        return "La aplicación no está instalada en ningún propietario.\n".to_owned();
    }
    let mut lines = String::new();
    for each in found {
        let scope = match (each.suspended, each.all_repositories) {
            (true, _) => "instalación suspendida",
            (false, true) => "todos sus repositorios",
            (false, false) => "repositorios elegidos",
        };
        let names: Vec<String> = each.repos.iter().map(|name| clean(name)).collect();
        writeln!(
            lines,
            "{} ({scope}): {}",
            clean(&each.owner),
            names.join(", ")
        )
        .ok();
    }
    lines
}

/// Inicia sesión si no la hay y enseña a qué da acceso.
pub(crate) fn login<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    extra: &Extra<'_>,
    cli: &Cli,
    sign_out: bool,
    runtime: &Runtime,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider + InstallationSource + RepoSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()> + Send,
{
    let ctx = Context::local();
    let github = use_case(app, extra);
    if sign_out {
        return match runtime.block_on(github.sign_out(&ctx)) {
            Ok(()) => {
                streams.note(
                    "Sesión cerrada en este equipo. Para retirar la autorización: GitHub → Settings → Applications.",
                );
                exit::OK
            }
            Err(error) => streams.fail(error),
        };
    }
    if cli.offline {
        streams.note("Conectar con GitHub necesita red: quita --offline.");
        return exit::USAGE;
    }
    let preferences = match runtime.block_on(app.config.preferences(&ctx)) {
        Ok(preferences) => preferences,
        Err(error) => return streams.fail(error.into()),
    };
    let Some(client_id) = preferences
        .github_app
        .client_id
        .or_else(|| BUILT_CLIENT_ID.map(str::to_owned))
    else {
        streams.note(
            "Esta compilación no trae GitHub App: pon github_app_client_id en config.toml (ver docs/github-app.md).",
        );
        return exit::FAILURE;
    };
    let session = match runtime.block_on(github.session(&ctx)) {
        Ok(session) => session,
        Err(error) => return streams.fail(error),
    };
    // Sin sesión o caducada, se vuelve a entrar.
    if session != SessionState::Active {
        let code = match runtime.block_on(extra.device.start(&client_id)) {
            Ok(code) => code,
            Err(error) => return failed(streams, error.into()),
        };
        streams.note(&format!(
            "Abre {} y escribe el código {}. Ctrl-C para cancelar.",
            code.verification_uri.as_str(),
            clean(&code.user_code)
        ));
        let waited = runtime.block_on(github.wait(&ctx, &client_id, &code, interrupt()));
        if let Err(error) = waited {
            return failed(streams, error);
        }
    }
    match runtime.block_on(github.installations(&ctx)) {
        Ok(found) => {
            let found: Vec<GitHubInstallationDto> = found.into_iter().map(Into::into).collect();
            streams.report(
                cli.json,
                &found,
                |found| installation_lines(found),
                exit::OK,
            )
        }
        // La autorización se retiró en GitHub con la sesión aún vigente aquí.
        Err(AppError::Source(FetchError::Failed(SyncError::Unauthorized))) => refused(streams),
        Err(error) => streams.fail(error),
    }
}

fn refused(streams: &mut Streams<'_>) -> u8 {
    streams.note(
        "GitHub ya no acepta la sesión: ciérrala con `pluton account github --sign-out` y vuelve a entrar.",
    );
    exit::ACCESS
}

pub(crate) fn add<G, S, D, C, K>(
    app: &App<'_, G, S, D, C, K>,
    extra: &Extra<'_>,
    cli: &Cli,
    owner: &str,
    runtime: &Runtime,
    streams: &mut Streams<'_>,
) -> u8
where
    G: IdentityProvider,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    if !is_owner_name(owner) {
        streams.note("Ese no es un nombre de propietario de GitHub.");
        return exit::USAGE;
    }
    if cli.offline {
        streams.note("Conectar una cuenta necesita red: quita --offline.");
        return exit::USAGE;
    }
    let ctx = Context::local();
    let connected = match runtime.block_on(use_case(app, extra).connect(&ctx, owner)) {
        Ok(connected) => connected,
        Err(AppError::Source(FetchError::Failed(SyncError::Unauthorized))) => {
            return refused(streams);
        }
        Err(error) => return streams.fail(error),
    };
    let hidden = match runtime.block_on(app.config.preferences(&ctx)) {
        Ok(preferences) => preferences.hidden_owners,
        Err(error) => return streams.fail(error.into()),
    };
    let now = app.clock.now();
    let report = ConnectedAccountDto {
        account: pluton_contract::AccountDto::new(connected.account, &hidden),
        readable: connected.readable.into_iter().map(Into::into).collect(),
    };
    streams.report(
        cli.json,
        &report,
        |report| render::connected(report, now.0),
        exit::OK,
    )
}
