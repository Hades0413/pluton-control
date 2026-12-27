use pluton_domain::access::Availability;
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::time::Timestamp;
use serde::Serialize;
use ts_rs::TS;

use crate::inbox::RepoRefDto;
use crate::repo::AvailabilityDto;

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

/// El último despliegue de cada entorno de un repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoDeployments")]
pub struct RepoDeploymentsDto {
    pub repo: RepoRefDto,
    /// «Sin permiso», «no disponible», «sin consultar» y una lista vacía son distintos.
    pub environments: AvailabilityDto<Vec<DeploymentDto>>,
    /// Cuándo se confirmó por última vez; `null` si nunca.
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
}

impl RepoDeploymentsDto {
    #[must_use]
    pub fn new(
        repo: RepoRefDto,
        environments: Availability<Vec<Deployment>>,
        updated_at: Option<Timestamp>,
    ) -> Self {
        let environments = environments.map(|all| all.into_iter().map(Into::into).collect());
        Self {
            repo,
            environments: match environments {
                Availability::Known(all) => AvailabilityDto::Known(all),
                Availability::NoPermission => AvailabilityDto::NoPermission,
                Availability::Unavailable => AvailabilityDto::Unavailable,
                Availability::NotSynced => AvailabilityDto::NotSynced,
            },
            updated_at: updated_at.map(|at| at.0),
        }
    }
}
