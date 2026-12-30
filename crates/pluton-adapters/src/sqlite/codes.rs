//! Cómo se escriben las enumeraciones del dominio. Un valor que no se reconoce es un error de lectura.

use pluton_application::ports::{RepoDataState, RepoResource};
use pluton_domain::access::AccessState;
use pluton_domain::account::OwnerType;
use pluton_domain::alert::{AlertState, Severity};
use pluton_domain::ci::{Conclusion, RunStatus, RunnerOrigin};
use pluton_domain::deployment::DeploymentState;
use pluton_domain::repo::Visibility;
use pluton_domain::sync::{Resource, SyncError};
use rusqlite::Row;
use rusqlite::types::{FromSqlError, Type};

/// Un texto guardado que no corresponde a ningún valor.
pub(super) fn corrupt(column: usize) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        column,
        Type::Text,
        Box::new(FromSqlError::InvalidType),
    )
}

/// Un valor que se guarda como un texto fijo.
pub(super) trait Code: Copy + PartialEq + 'static {
    const CODES: &'static [(Self, &'static str)];

    fn code(self) -> &'static str {
        // Todas las variantes están en la tabla: lo comprueba una prueba.
        Self::CODES
            .iter()
            .find(|(value, _)| *value == self)
            .map_or("", |(_, code)| code)
    }

    fn read(row: &Row<'_>, column: usize) -> rusqlite::Result<Self> {
        let text = row.get_ref(column)?.as_str()?;
        Self::CODES
            .iter()
            .find(|(_, code)| *code == text)
            .map(|&(value, _)| value)
            .ok_or_else(|| corrupt(column))
    }
}

macro_rules! codes {
    ($type:ty { $($value:expr => $code:literal),+ $(,)? }) => {
        impl Code for $type {
            const CODES: &'static [(Self, &'static str)] = &[$(($value, $code)),+];
        }
    };
}

codes!(OwnerType { OwnerType::User => "user", OwnerType::Organization => "organization" });
codes!(AccessState {
    AccessState::Granted => "granted",
    AccessState::PendingApproval => "pending_approval",
    AccessState::Unauthorized => "unauthorized",
    AccessState::KeyringLocked => "keyring_locked",
});
codes!(Visibility {
    Visibility::Public => "public",
    Visibility::Private => "private",
    Visibility::Internal => "internal",
});
codes!(Severity {
    Severity::Low => "low",
    Severity::Medium => "medium",
    Severity::High => "high",
    Severity::Critical => "critical",
});
codes!(AlertState {
    AlertState::Open => "open",
    AlertState::Dismissed => "dismissed",
    AlertState::Fixed => "fixed",
});
codes!(RunnerOrigin {
    RunnerOrigin::GitHubHosted => "github",
    RunnerOrigin::SelfHosted => "self_hosted",
});
codes!(RunStatus {
    RunStatus::Queued => "queued",
    RunStatus::Waiting => "waiting",
    RunStatus::InProgress => "in_progress",
    RunStatus::Completed(Conclusion::Success) => "success",
    RunStatus::Completed(Conclusion::Failure) => "failure",
    RunStatus::Completed(Conclusion::Cancelled) => "cancelled",
    RunStatus::Completed(Conclusion::Skipped) => "skipped",
    RunStatus::Completed(Conclusion::Neutral) => "neutral",
    RunStatus::Completed(Conclusion::TimedOut) => "timed_out",
    RunStatus::Completed(Conclusion::ActionRequired) => "action_required",
    RunStatus::Completed(Conclusion::StartupFailure) => "startup_failure",
    RunStatus::Completed(Conclusion::Stale) => "stale",
});
codes!(DeploymentState {
    DeploymentState::Pending => "pending",
    DeploymentState::Queued => "queued",
    DeploymentState::InProgress => "in_progress",
    DeploymentState::Success => "success",
    DeploymentState::Failure => "failure",
    DeploymentState::Error => "error",
    DeploymentState::Inactive => "inactive",
});
codes!(RepoResource {
    RepoResource::DependabotAlerts => "dependabot_alerts",
    RepoResource::SecretAlerts => "secret_alerts",
    RepoResource::PullRequests => "pull_requests",
    RepoResource::Runs => "runs",
    RepoResource::Deployments => "deployments",
});
codes!(RepoDataState {
    RepoDataState::Synced => "synced",
    RepoDataState::NoPermission => "no_permission",
    RepoDataState::Unavailable => "unavailable",
});
codes!(Resource {
    Resource::Repos => "repos",
    Resource::DependabotAlerts => "dependabot_alerts",
    Resource::SecretAlerts => "secret_alerts",
    Resource::PullRequests => "pull_requests",
    Resource::Runs => "runs",
    Resource::Deployments => "deployments",
});
codes!(SyncError {
    SyncError::Network => "network",
    SyncError::Slow => "slow",
    SyncError::RateLimited => "rate_limited",
    SyncError::Unauthorized => "unauthorized",
    SyncError::Forbidden => "forbidden",
    SyncError::Server => "server",
    SyncError::InvalidResponse => "invalid_response",
    SyncError::Keyring => "keyring",
});
