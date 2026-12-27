//! Casos de uso: orquestan los puertos. Sin Tauri, sin red, sin disco y sin reloj del sistema.

mod accounts;
mod ci;
mod context;
mod error;
pub mod ports;
mod repos;
mod scope;
mod sync;
mod today;

pub use accounts::{ConnectAccount, ConnectedAccount, DisconnectAccount};
pub use ci::{CiSnapshot, GetRunDetail, ReadStepLog, RunDetail, StepLog, WatchCi, WatchedRun};
pub use context::{Context, ProfileId, UserId};
pub use error::AppError;
pub use repos::{ListRepoHealth, RepoOverview};
pub use secrecy::SecretString;
pub use sync::{SourceFailure, SyncData, SyncReport};
pub use today::{GetTodayInbox, TodayInbox};

use pluton_domain::{AppInfo, AppInfoSource};

/// Caso de uso: identidad de la aplicación.
pub struct GetAppInfo<S> {
    source: S,
}

impl<S: AppInfoSource> GetAppInfo<S> {
    pub fn new(source: S) -> Self {
        Self { source }
    }

    pub fn execute(&self) -> AppInfo {
        self.source.app_info()
    }
}
