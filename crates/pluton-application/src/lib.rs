//! Casos de uso: orquestan los puertos. Sin Tauri, sin red, sin disco y sin reloj del sistema (el planificador usa los
//! temporizadores de Tokio para saber cuándo mirar, y el puerto [`ports::Clock`] para saber qué toca).

mod accounts;
mod assistant;
mod ci;
mod context;
mod deployments;
mod details;
mod error;
mod github_app;
mod live;
mod note;
mod notices;
mod pause;
pub mod ports;
mod repos;
mod schedule;
mod scope;
mod status;
mod sync;
mod today;
mod triage;
mod updates;

pub use accounts::{ConnectAccount, ConnectedAccount, DisconnectAccount, ListAccounts};
pub use assistant::{
    AiAnswer, Assistant, AssistantError, AssistantStatus, Conversation, MAX_KEY, PreparedRequest,
    RepoSharing, Subject,
};
pub use ci::{CiSnapshot, GetRunDetail, ReadStepLog, RunDetail, StepRef, WatchCi, WatchedRun};
pub use context::{Context, ProfileId, UserId};
pub use deployments::{ListDeployments, RepoDeployments};
pub use details::GetDetail;
pub use error::AppError;
pub use github_app::{
    AppSecrets, AppTokens, AuthError, DeviceAuthorizer, DeviceCode, GitHubApp, InstallationAccess,
    LoginError, MARKER, Poll, SessionLock, SessionState,
};
pub use live::{LiveRun, LiveRuns};
pub use note::{NoteError, WeeklyNote, WrittenNote};
pub use notices::{AnnounceNews, Announcement, Conditions, Digest};
pub use pluton_domain::log::{LogTail, StepLog};
pub use repos::{ListRepoHealth, RepoOverview};
pub use schedule::{
    Activity, PassOutcome, RefreshRequests, RefreshStep, Scheduler, SchedulerStatus, period,
};
pub use secrecy::SecretString;
pub use status::{DataStatus, GetDataStatus};
pub use sync::{SourceFailure, SyncData, SyncReport, SyncScope};
pub use today::{GetTodayInbox, TodayInbox};
pub use triage::{ForgetExcluded, PostponeItems, restore_items};
pub use updates::{CheckForUpdate, UpdateStatus};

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
