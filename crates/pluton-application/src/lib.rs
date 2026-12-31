//! Casos de uso: orquestan los puertos. Sin Tauri, sin red, sin disco y sin reloj del sistema (el planificador usa los
//! temporizadores de Tokio para saber cuándo mirar, y el puerto [`ports::Clock`] para saber qué toca).

mod accounts;
mod assistant;
mod audit;
mod calendar;
mod ci;
mod context;
mod deployments;
mod details;
mod error;
mod git_journal;
mod github_app;
mod insight;
mod install;
mod inventory;
mod live;
mod local_git;
mod note;
mod notices;
mod pause;
mod pc;
pub mod ports;
mod pulls;
mod remote;
mod repos;
mod schedule;
mod scope;
mod status;
mod sync;
mod today;
mod trends;
mod triage;
mod updates;

pub use accounts::{ConnectAccount, ConnectedAccount, DisconnectAccount, ListAccounts};
pub use assistant::{
    AiAnswer, Assistant, AssistantError, AssistantStatus, Conversation, MAX_KEY, PreparedRequest,
    RepoSharing, Subject,
};
pub use audit::{
    AuditOverview, AuditRun, DAILY, GetAuditReport, RepoAudit, RuleSummary, RunAudit, SetAuditRule,
};
pub use calendar::{
    CalendarEntryView, CalendarError, ExpirationDraft, ExportCalendar, GetExpirations,
    RemoveExpiration, SaveExpiration,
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
pub use insight::{
    GetBranchGraph, GetCommit, GetRepoOverview, GetRunHistory, GetRunInsight, GetWorkflowFile,
};
pub use install::{DownloadUpdate, InstallError, ReadyPackage, verify_package};
pub use inventory::{Candidate, GetInventory, Inventory, SetInventoryMonths, SetRepoKept};
pub use live::{LiveRun, LiveRuns};
pub use local_git::{CheckDependencies, CloneSource, LocalGit, LocalGitError};
pub use note::{NoteError, WeeklyNote, WrittenNote};
pub use notices::{AnnounceNews, Announcement, Conditions, Digest};
pub use pc::ReadPc;
pub use pluton_domain::log::{LogTail, StepLog};
pub use pulls::{ListPullRequests, OpenPull};
pub use remote::{ActOnGitHub, RemoteError, ReuseToken};
pub use repos::{ListRepoHealth, RepoOverview};
pub use schedule::{
    Activity, PassOutcome, Refresh, RefreshRequests, RefreshStep, Scheduler, SchedulerStatus,
    SyncActivity, period,
};
pub use secrecy::SecretString;
pub use status::{DataGap, DataStatus, GapReason, GetDataStatus};
pub use sync::{SourceFailure, SyncData, SyncReport, SyncScope};
pub use today::{GetTodayInbox, TodayInbox};
pub use trends::{Trends, local_day};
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
