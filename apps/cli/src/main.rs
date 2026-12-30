//! Composición de `pluton`: adaptadores reales, rutas XDG, `runtime` y señales.

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use clap::error::ErrorKind;
use pluton_adapters::{
    AiHttp, CacheError, DeviceFlow, GitHubClient, LocalCalendarFiles, LocalConfig, LocalNoteFiles,
    LocalState, SecretServiceStore, SqliteRepository, SystemClock, cache_path, config_dir,
    state_dir,
};
use pluton_application::AppSecrets;
use pluton_application::ports::SecretStore;
use pluton_cli::{
    AccountCommand, App, Cli, Command, Extra, StdinInput, Streams, describe, exit,
    parse_error_message, run, run_extra, run_planning,
};
use tokio::signal::unix::{SignalKind, signal};

/// Lo que se espera al salir a que acabe de guardarse la sesión renovada.
const SETTLE: Duration = Duration::from_secs(25);

fn main() -> ExitCode {
    let args: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return usage(&error, &args),
    };
    let mut err = io::stderr().lock();
    match start(&cli, &mut err) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            // Sin salida de error no hay a quién avisar.
            writeln!(err, "{message}").ok();
            ExitCode::from(exit::FAILURE)
        }
    }
}

/// La ayuda y la versión salen como las escribe `clap`; los errores que podrían repetir un token, no.
fn usage(error: &clap::Error, args: &[String]) -> ExitCode {
    let informative = matches!(
        error.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    );
    match parse_error_message(args).filter(|_| !informative) {
        Some(message) => {
            writeln!(io::stderr(), "{message}").ok();
        }
        None => {
            // Una tubería cerrada no es un fallo.
            error.print().ok();
        }
    }
    ExitCode::from(if informative { exit::OK } else { exit::USAGE })
}

fn directory(variable: &str) -> Option<PathBuf> {
    env::var_os(variable).map(PathBuf::from)
}

/// Todo lo que bloquea se hace aquí, fuera del `runtime`.
fn start(cli: &Cli, err: &mut dyn Write) -> Result<u8, &'static str> {
    let home = directory("HOME");
    let path = cache_path(directory("XDG_DATA_HOME").as_deref(), home.as_deref())
        .ok_or("No se sabe dónde guardar la caché: define HOME o XDG_DATA_HOME.")?;
    let data = SqliteRepository::open(&path).map_err(|error| match error {
        CacheError::InUse => {
            "La caché está en uso por otro proceso y no se puede abrir (puede estar dañada o ser de una versión más \
             nueva). Cierra Plutón Control y repite. No se ha borrado nada."
        }
        CacheError::Unavailable => {
            "No se pudo abrir la caché: revisa permisos, espacio libre y que no sea un enlace."
        }
    })?;
    if data.was_recreated() {
        writeln!(
            err,
            "La caché no se podía usar y se ha creado de nuevo: vuelve a añadir tus cuentas."
        )
        .ok();
    }
    let github =
        GitHubClient::new().map_err(|_| "No se pudo preparar la conexión segura (TLS).")?;
    let config = LocalConfig::new(config_dir(
        directory("XDG_CONFIG_HOME").as_deref(),
        home.as_deref(),
    ));
    report_config(&config, err);
    let state = LocalState::new(state_dir(
        directory("XDG_STATE_HOME").as_deref(),
        home.as_deref(),
    ));
    // Las cuentas conectadas con la GitHub App se resuelven aquí; las de token, como siempre.
    let secrets = AppSecrets::new(
        SecretServiceStore::new(),
        DeviceFlow::default(),
        SystemClock,
        state.clone(),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|_| "No se pudo arrancar.")?;

    let app = App {
        github: &github,
        secrets: &secrets,
        data: &data,
        config: &config,
        clock: &SystemClock,
        state: &state,
    };
    let mut input = StdinInput;
    let mut out = io::stdout().lock();
    let mut streams = Streams { out: &mut out, err };
    let code = if matches!(
        cli.command,
        Some(Command::Audit | Command::Expirations { .. })
    ) {
        let files = LocalCalendarFiles::new(home);
        run_planning(&app, &files, cli, &runtime, &mut streams, signals)
    } else if matches!(
        cli.command,
        Some(
            Command::Ai(_)
                | Command::Note
                | Command::Account(
                    AccountCommand::Github { .. } | AccountCommand::Add { github: true, .. }
                )
        )
    ) {
        let extra = Extra {
            ai: &AiHttp::default(),
            files: &LocalNoteFiles::default(),
            device: &DeviceFlow::default(),
        };
        run_extra(
            &app,
            &extra,
            cli,
            &runtime,
            &mut input,
            &mut streams,
            signals,
        )
    } else {
        run(&app, cli, &runtime, &mut input, &mut streams, signals)
    };
    // Una renovación de la sesión a medias sí: GitHub ya habrá anulado la anterior.
    runtime.block_on(secrets.settle(SETTLE));
    // No se espera a una llamada al llavero que se haya quedado colgada.
    runtime.shutdown_background();
    Ok(code)
}

/// Lo que está mal en los archivos, antes de nada. Con `labels.toml` roto, la orden falla después.
fn report_config(config: &LocalConfig, err: &mut dyn Write) {
    let mut problems = config.load_preferences().problems;
    problems.extend(config.load_labels().err());
    for problem in &problems {
        writeln!(err, "{}", describe(problem)).ok();
    }
}

/// Acaba con Ctrl-C o SIGTERM.
async fn signals() {
    let (Ok(mut interrupt), Ok(mut terminate)) = (
        signal(SignalKind::interrupt()),
        signal(SignalKind::terminate()),
    ) else {
        // Sin manejadores queda el comportamiento normal de las señales.
        return std::future::pending().await;
    };
    tokio::select! {
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
    }
}
