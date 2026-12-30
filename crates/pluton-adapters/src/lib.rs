//! Implementaciones de los puertos del dominio.

mod ai;
#[cfg(unix)]
mod autostart;
#[cfg(unix)]
mod calendar_files;
mod config;
mod fonts;
#[cfg(unix)]
mod git;
mod github;
mod local;
#[cfg(unix)]
mod note_files;
#[cfg(unix)]
mod packages;
#[cfg(unix)]
mod sqlite;
#[cfg(unix)]
mod state;
#[cfg(unix)]
mod system;
#[cfg(unix)]
mod themes;

#[cfg(unix)]
pub use state::{LocalState, state_dir};

#[cfg(unix)]
pub use sqlite::{CacheError, SqliteRepository, cache_path};

pub use ai::{AiHttp, Timeouts as AiTimeouts};
#[cfg(unix)]
pub use autostart::{Autostart, HIDDEN_ARGUMENT};
pub use config::{
    ConfigWriteError, EditRefused, LabelsEdit, LoadedPreferences, LocalConfig, config_dir,
};
pub use fonts::{FontFamilies, installed_fonts};
#[cfg(unix)]
pub use git::GitCli;
pub use github::{ClientError, DeviceFlow, GitHubClient};

/// El *client ID* público con el que se compiló, si se compiló con uno. `github_app_client_id` en `config.toml` manda.
pub const BUILT_CLIENT_ID: Option<&str> = option_env!("PLUTON_GITHUB_APP_CLIENT_ID");
pub const BUILT_APP_SLUG: Option<&str> = option_env!("PLUTON_GITHUB_APP_SLUG");
#[cfg(unix)]
pub use calendar_files::LocalCalendarFiles;
pub use local::SystemClock;
#[cfg(unix)]
pub use note_files::LocalNoteFiles;
#[cfg(unix)]
pub use packages::{LocalPackages, updates_dir};
#[cfg(unix)]
pub use system::LocalSystem;
#[cfg(unix)]
pub use themes::{LocalThemes, ThemeFile, ThemeWriteError, parse_theme};

#[cfg(target_os = "linux")]
mod keyring;

#[cfg(target_os = "linux")]
pub use keyring::SecretServiceStore;

#[cfg(target_os = "linux")]
pub mod desktop_bus;

use pluton_domain::{AppInfo, AppInfoSource};

/// Identidad tomada de los datos de compilación.
pub struct BuildInfo;

impl AppInfoSource for BuildInfo {
    fn app_info(&self) -> AppInfo {
        AppInfo::new("Plutón Control", env!("CARGO_PKG_VERSION"))
    }
}

#[cfg(test)]
mod tests {
    use super::BuildInfo;
    use pluton_domain::AppInfoSource;

    #[test]
    fn reports_the_package_version() {
        assert_eq!(BuildInfo.app_info().version, env!("CARGO_PKG_VERSION"));
    }
}
