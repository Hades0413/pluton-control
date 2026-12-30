//! Salud de cada repositorio, calculada solo con la caché.

use std::collections::HashMap;

use pluton_domain::access::Availability;
use pluton_domain::alert::{AlertKind, AlertState};
use pluton_domain::ci::default_branch_status;
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::labels::Label;
use pluton_domain::repo::{AlertCounts, Repo, RepoFreshness, RepoHealth};
use pluton_domain::sync::Resource;
use pluton_domain::time::Timestamp;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository, RepoDataState, RepoDataStatus, RepoResource};
use crate::scope;

pub struct ListRepoHealth<'a, D, C> {
    pub data: &'a D,
    pub config: &'a C,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoOverview {
    pub repo: Repo,
    pub labels: Vec<Label>,
    pub health: RepoHealth,
}

fn count<T>(items: impl Iterator<Item = T>) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

fn group<T>(items: &[T], repo: impl Fn(&T) -> RepoId) -> HashMap<RepoId, Vec<&T>> {
    let mut groups: HashMap<RepoId, Vec<&T>> = HashMap::new();
    for item in items {
        groups.entry(repo(item)).or_default().push(item);
    }
    groups
}

impl<D: DataRepository, C: ConfigRepository> ListRepoHealth<'_, D, C> {
    /// Ordenados por propietario y nombre.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context) -> Result<Vec<RepoOverview>, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let mut repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        repos.sort_by(|a, b| (&a.owner, &a.name).cmp(&(&b.owner, &b.name)));

        let states: HashMap<(RepoId, RepoResource), RepoDataStatus> = self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .map(|status| ((status.repo, status.resource), status))
            .collect();
        let listed: HashMap<AccountId, Timestamp> = self
            .data
            .sync_states(ctx)
            .await?
            .into_iter()
            .filter(|state| state.resource == Resource::Repos)
            .filter_map(|state| Some((state.account_id, state.last_ok?)))
            .collect();
        let alerts = self.data.alerts(ctx).await?;
        let pull_requests = self.data.pull_requests(ctx).await?;
        let runs = self.data.deciding_runs(ctx).await?;
        let alerts = group(&alerts, |alert| alert.repo_id);
        let pull_requests = group(&pull_requests, |pull_request| pull_request.repo_id);
        let runs = group(&runs, |run| run.repo_id);

        let overviews = repos.into_iter().map(|repo| {
            let id = repo.id;
            let updated_at = |resource| states.get(&(id, resource)).and_then(|s| s.updated_at);
            let state = |resource| match states.get(&(id, resource)).map(|s| s.state) {
                Some(RepoDataState::Synced) => Availability::Known(()),
                Some(RepoDataState::NoPermission) => Availability::NoPermission,
                Some(RepoDataState::Unavailable) => Availability::Unavailable,
                None => Availability::NotSynced,
            };
            let alerts_of = || alerts.get(&id).into_iter().flatten().copied();
            let health = RepoHealth {
                repo_id: id,
                dependabot: state(RepoResource::DependabotAlerts)
                    .map(|()| AlertCounts::of_open(alerts_of())),
                secrets: state(RepoResource::SecretAlerts).map(|()| {
                    count(alerts_of().filter(|alert| {
                        alert.state == AlertState::Open
                            && matches!(alert.kind, AlertKind::SecretScanning { .. })
                    }))
                }),
                open_pull_requests: state(RepoResource::PullRequests)
                    .map(|()| count(pull_requests.get(&id).into_iter().flatten())),
                default_branch_ci: state(RepoResource::Runs).map(|()| {
                    default_branch_status(&repo, runs.get(&id).into_iter().flatten().copied())
                }),
                updated: RepoFreshness {
                    repo: listed.get(&repo.account_id).copied(),
                    dependabot: updated_at(RepoResource::DependabotAlerts),
                    secrets: updated_at(RepoResource::SecretAlerts),
                    pull_requests: updated_at(RepoResource::PullRequests),
                    runs: updated_at(RepoResource::Runs),
                    deployments: updated_at(RepoResource::Deployments),
                },
            };
            RepoOverview {
                labels: rules.labels_for(&repo.owner, &repo.name),
                repo,
                health,
            }
        });
        Ok(overviews.collect())
    }
}
