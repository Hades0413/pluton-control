use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use serde::Serialize;
use ts_rs::TS;

mirror_enum!(ResourceDto as "Resource" from Resource {
    Repos, DependabotAlerts, SecretAlerts, PullRequests, Runs, Deployments,
});
mirror_enum!(SyncErrorDto as "SyncError" from SyncError {
    Network, Slow, RateLimited, Unauthorized, Forbidden, Server, InvalidResponse, Keyring,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "SyncFailure")]
pub struct SyncFailureDto {
    pub error: SyncErrorDto,
    #[ts(type = "number")]
    pub at: i64,
}

impl From<SyncFailure> for SyncFailureDto {
    fn from(failure: SyncFailure) -> Self {
        Self {
            error: failure.error.into(),
            at: failure.at.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SyncState")]
pub struct SyncStateDto {
    pub account_id: String,
    pub resource: ResourceDto,
    #[ts(type = "number | null")]
    pub last_ok: Option<i64>,
    pub last_error: Option<SyncFailureDto>,
}

impl From<SyncState> for SyncStateDto {
    fn from(state: SyncState) -> Self {
        Self {
            account_id: state.account_id.0.to_string(),
            resource: state.resource.into(),
            last_ok: state.last_ok.map(|at| at.0),
            last_error: state.last_error.map(Into::into),
        }
    }
}
