//! Despliegues por entorno.

use std::collections::{BTreeMap, HashMap};

use crate::id::{DeploymentId, RepoId};
use crate::link::GitHubUrl;
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeploymentState {
    Pending,
    Queued,
    InProgress,
    Success,
    Failure,
    Error,
    Inactive,
}

impl DeploymentState {
    #[must_use]
    pub fn is_failed(self) -> bool {
        matches!(self, Self::Failure | Self::Error)
    }

    /// Dice cómo quedó el entorno. «Inactivo» también: se retiró, así que un fallo anterior ya no es lo último.
    #[must_use]
    pub fn is_final(self) -> bool {
        matches!(self, Self::Success | Self::Inactive) || self.is_failed()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub id: DeploymentId,
    pub repo_id: RepoId,
    pub environment: String,
    pub version: String,
    pub state: DeploymentState,
    pub created_at: Timestamp,
    pub actor: String,
    pub url: GitHubUrl,
}

/// El despliegue más reciente de cada entorno (su versión y su estado), por nombre de entorno.
#[must_use]
pub fn latest_by_environment<'a>(
    deployments: impl IntoIterator<Item = &'a Deployment>,
) -> Vec<&'a Deployment> {
    let mut latest: BTreeMap<&str, &Deployment> = BTreeMap::new();
    for deployment in deployments {
        let current = latest
            .entry(deployment.environment.as_str())
            .or_insert(deployment);
        if (deployment.created_at, deployment.id) > (current.created_at, current.id) {
            *current = deployment;
        }
    }
    latest.into_values().collect()
}

/// Entornos cuyo último despliegue terminado falló.
#[must_use]
pub fn failed_deployments<'a>(
    deployments: impl IntoIterator<Item = &'a Deployment>,
) -> Vec<&'a Deployment> {
    let mut latest: HashMap<(RepoId, &str), &Deployment> = HashMap::new();
    for deployment in deployments {
        if !deployment.state.is_final() {
            continue;
        }
        let key = (deployment.repo_id, deployment.environment.as_str());
        let current = latest.entry(key).or_insert(deployment);
        if (deployment.created_at, deployment.id) > (current.created_at, current.id) {
            *current = deployment;
        }
    }
    latest
        .into_values()
        .filter(|deployment| deployment.state.is_failed())
        .collect()
}
