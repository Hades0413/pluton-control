//! Última versión y estado de cada entorno, calculados solo con la caché.

use std::collections::HashMap;

use pluton_domain::access::Availability;
use pluton_domain::deployment::{Deployment, latest_by_environment};
use pluton_domain::id::RepoId;
use pluton_domain::repo::Repo;
use pluton_domain::time::Timestamp;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository, RepoDataState, RepoDataStatus, RepoResource};
use crate::scope;

pub struct ListDeployments<'a, D, C> {
    pub data: &'a D,
    pub config: &'a C,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoDeployments {
    pub repo: Repo,
    /// El último de cada entorno. «Sin permiso», «no disponible», «sin consultar» y una lista vacía son distintos.
    pub environments: Availability<Vec<Deployment>>,
    /// Última vez que se confirmó el dato. «Sin permiso» conserva la anterior.
    pub updated_at: Option<Timestamp>,
}

impl<D: DataRepository, C: ConfigRepository> ListDeployments<'_, D, C> {
    /// Un elemento por repositorio visible, por propietario y nombre.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context) -> Result<Vec<RepoDeployments>, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let mut repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        repos.sort_by(|a, b| (&a.owner, &a.name).cmp(&(&b.owner, &b.name)));
        let synced: HashMap<RepoId, RepoDataStatus> = self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .filter(|status| status.resource == RepoResource::Deployments)
            .map(|status| (status.repo, status))
            .collect();
        let cached = self.data.deployments(ctx).await?;
        let mut grouped: HashMap<RepoId, Vec<&Deployment>> = HashMap::new();
        for deployment in &cached {
            grouped
                .entry(deployment.repo_id)
                .or_default()
                .push(deployment);
        }

        Ok(repos
            .into_iter()
            .map(|repo| {
                let status = synced.get(&repo.id);
                let environments = match status.map(|status| status.state) {
                    Some(RepoDataState::Synced) => {
                        let all = grouped.get(&repo.id).into_iter().flatten().copied();
                        Availability::Known(
                            latest_by_environment(all).into_iter().cloned().collect(),
                        )
                    }
                    Some(RepoDataState::NoPermission) => Availability::NoPermission,
                    Some(RepoDataState::Unavailable) => Availability::Unavailable,
                    None => Availability::NotSynced,
                };
                RepoDeployments {
                    repo,
                    environments,
                    updated_at: status.and_then(|status| status.updated_at),
                }
            })
            .collect())
    }
}
