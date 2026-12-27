use pluton_domain::deployment::{Deployment, DeploymentState};
use serde::Serialize;
use ts_rs::TS;

mirror_enum!(DeploymentStateDto as "DeploymentState" from DeploymentState {
    Pending, Queued, InProgress, Success, Failure, Error, Inactive,
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Deployment")]
pub struct DeploymentDto {
    pub id: String,
    pub repo_id: String,
    pub environment: String,
    pub version: String,
    pub state: DeploymentStateDto,
    #[ts(type = "number")]
    pub created_at: i64,
    pub actor: String,
    pub url: String,
}

impl From<Deployment> for DeploymentDto {
    fn from(deployment: Deployment) -> Self {
        Self {
            id: deployment.id.0.to_string(),
            repo_id: deployment.repo_id.0.to_string(),
            environment: deployment.environment,
            version: deployment.version,
            state: deployment.state.into(),
            created_at: deployment.created_at.0,
            actor: deployment.actor,
            url: deployment.url.into_string(),
        }
    }
}
