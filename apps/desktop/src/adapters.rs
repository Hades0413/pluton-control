//! Los adaptadores reales, creados una sola vez.

use std::env;
use std::path::PathBuf;

use pluton_adapters::{
    AiHttp, Autostart, CacheError, DeviceFlow, GitCli, GitHubClient, LocalConfig, LocalNoteFiles,
    LocalPackages, LocalState, LocalSystem, SecretServiceStore, SqliteRepository, SystemClock,
    cache_path, config_dir, installed_fonts, state_dir, updates_dir,
};
use pluton_application::{AppSecrets, LocalGit};
use pluton_contract::ErrorCodeDto;

use crate::assistant::Chat;
use crate::backend::{Core, Ports};
use crate::git::GitDesk;
use crate::github_app::Login;
use crate::planning::AuditState;
use crate::settings::Desktop;
use crate::update::Updater;

pub struct System;

impl Ports for System {
    type GitHub = GitHubClient;
    // Las cuentas conectadas con la GitHub App se resuelven (y renuevan) aquí; las de token, como siempre.
    type Secrets = AppSecrets<SecretServiceStore, DeviceFlow, SystemClock, LocalState>;
    type Data = SqliteRepository;
    type Config = LocalConfig;
    type Clock = SystemClock;
}

pub fn directory(variable: &str) -> Option<PathBuf> {
    env::var_os(variable).map(PathBuf::from)
}

/// Bloquea (disco y certificados): se llama desde un hilo propio.
pub fn open(config: LocalConfig) -> Result<Core<System>, ErrorCodeDto> {
    let home = directory("HOME");
    let path = cache_path(directory("XDG_DATA_HOME").as_deref(), home.as_deref())
        .ok_or(ErrorCodeDto::CacheUnavailable)?;
    let data = SqliteRepository::open(&path).map_err(|error| {
        tracing::warn!(%error, "the application starts without data");
        match error {
            CacheError::InUse => ErrorCodeDto::CacheInUse,
            CacheError::Unavailable => ErrorCodeDto::CacheUnavailable,
        }
    })?;
    let state = LocalState::new(state_dir(
        directory("XDG_STATE_HOME").as_deref(),
        home.as_deref(),
    ));
    let github = GitHubClient::new().map_err(|_| ErrorCodeDto::StartupFailed)?;
    Ok(Core {
        cache_recreated: data.was_recreated(),
        github,
        secrets: AppSecrets::new(
            SecretServiceStore::new(),
            DeviceFlow::default(),
            SystemClock,
            state.clone(),
        ),
        data,
        config,
        clock: SystemClock,
        state,
        ai: AiHttp::default(),
        chat: Chat::default(),
        note_files: LocalNoteFiles::default(),
        device: DeviceFlow::default(),
        login: Login::default(),
        audit: AuditState::default(),
    })
}

/// «Git local»: el `git` del equipo con el entorno de la persona, y su lista junto al resto del estado.
pub fn git() -> GitDesk {
    let home = directory("HOME");
    let state = LocalState::new(state_dir(
        directory("XDG_STATE_HOME").as_deref(),
        home.as_deref(),
    ));
    GitDesk::new(
        LocalGit::new(
            GitCli::new(env::vars_os().filter(|(name, _)| name != crate::lean::NO_GPU)),
            state,
            home,
        ),
        crate::git::pick_folder,
        crate::desktop::open_in_browser,
    )
}

/// Los ajustes, con las rutas reales del usuario.
pub fn desktop() -> Desktop {
    let home = directory("HOME");
    let config_home = directory("XDG_CONFIG_HOME");
    // En un AppImage lo que hay que abrir es el paquete, no el ejecutable desempaquetado.
    let executable = directory("APPIMAGE").or_else(|| env::current_exe().ok());
    Desktop::new(
        LocalConfig::new(config_dir(config_home.as_deref(), home.as_deref())),
        Autostart::new(config_home.as_deref(), home.as_deref(), executable),
        home,
        installed_fonts,
    )
    .with_system(LocalSystem::default())
}

/// Las descargas de la propia aplicación, en la caché del usuario.
pub fn updater() -> Updater {
    let home = directory("HOME");
    let dir = updates_dir(directory("XDG_CACHE_HOME").as_deref(), home.as_deref());
    let executable = env::current_exe().ok();
    Updater::new(
        LocalPackages::new(dir, executable.as_deref()),
        home,
        crate::desktop::open_in_browser,
    )
}
