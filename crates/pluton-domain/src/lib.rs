//! Entidades, reglas y puertos. Sin Tauri, sin red y sin disco.
//!
//! El dominio no lee el reloj: toda regla que dependa de la hora la recibe como parámetro.

pub mod access;
pub mod account;
pub mod ai;
pub mod alert;
pub mod archive;
pub mod audit;
pub mod ci;
pub mod commit;
pub mod config;
pub mod deployment;
pub mod detail;
pub mod diff;
pub mod expiry;
pub mod git;
pub mod graph;
pub mod ics;
pub mod id;
pub mod inbox;
pub mod insight;
pub mod interface;
pub mod labels;
pub mod link;
pub mod log;
pub mod mask;
pub mod note;
pub mod notice;
pub mod pc;
pub mod preferences;
pub mod profile;
pub mod pull_request;
pub mod release;
pub mod remote;
pub mod repo;
pub mod status;
pub mod sync;
pub mod text;
pub mod theme;
pub mod time;
pub mod trend;
pub mod triage;

/// Identidad de la aplicación en ejecución.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

/// Puerto: de dónde sale la identidad de la aplicación.
pub trait AppInfoSource {
    fn app_info(&self) -> AppInfo;
}

impl AppInfo {
    #[must_use]
    pub fn new(name: &str, version: &str) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AppInfo;

    #[test]
    fn keeps_name_and_version() {
        let info = AppInfo::new("name", "1.2.3");

        assert_eq!(info.name, "name");
        assert_eq!(info.version, "1.2.3");
    }
}
