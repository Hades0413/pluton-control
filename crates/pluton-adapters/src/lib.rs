//! Implementaciones de los puertos del dominio.

mod github;
#[cfg(unix)]
mod sqlite;

#[cfg(unix)]
pub use sqlite::{SqliteRepository, cache_path};

pub use github::{ClientError, GitHubClient};

#[cfg(target_os = "linux")]
mod keyring;

#[cfg(target_os = "linux")]
pub use keyring::SecretServiceStore;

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
