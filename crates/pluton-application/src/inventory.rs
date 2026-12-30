//! Inventario y limpieza: qué repositorios quizá convenga archivar, con la caché. Nada cambia en GitHub.

use std::collections::{HashMap, HashSet};

use pluton_domain::alert::AlertState;
use pluton_domain::archive::{Activity, ArchiveReason, MONTH_CHOICES, archive_reasons};
use pluton_domain::id::RepoId;
use pluton_domain::repo::Repo;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    Clock, ConfigRepository, DataRepository, PlanningStore, RepoDataState, RepoResource,
};
use crate::scope;

/// Un repositorio que se propone archivar, o que la persona ha decidido conservar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub repo: Repo,
    pub reasons: Vec<ArchiveReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub months: u16,
    /// Lo que más tiempo lleva parado, primero.
    pub suggested: Vec<Candidate>,
    /// Lo que se propondría si no se hubiera decidido conservar.
    pub kept: Vec<Candidate>,
}

pub struct GetInventory<'a, D, C, K, P> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub state: &'a P,
}

impl<D, C, K, P> GetInventory<'_, D, C, K, P>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    P: PlanningStore,
{
    /// Lo excluido y lo oculto no salen.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración, la caché o lo guardado.
    pub async fn execute(&self, ctx: &Context) -> Result<Inventory, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let mut repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let planning = self.state.planning(ctx).await?;
        let synced: HashSet<(RepoId, RepoResource)> = self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .filter(|status| status.state == RepoDataState::Synced)
            .map(|status| (status.repo, status.resource))
            .collect();
        let mut pulls: HashMap<RepoId, u32> = HashMap::new();
        for pull in self.data.pull_requests(ctx).await? {
            *pulls.entry(pull.repo_id).or_default() += 1;
        }
        let mut alerts: HashMap<RepoId, u32> = HashMap::new();
        for alert in self.data.alerts(ctx).await? {
            if alert.state == AlertState::Open {
                *alerts.entry(alert.repo_id).or_default() += 1;
            }
        }
        let with_runs: HashSet<RepoId> = self
            .data
            .run_activity(ctx)
            .await?
            .into_iter()
            .map(|activity| activity.repo)
            .collect();
        let now = self.clock.now();
        repos.sort_by_key(|repo| (repo.last_activity, repo.id));
        let mut inventory = Inventory {
            months: planning.months,
            suggested: Vec::new(),
            kept: Vec::new(),
        };
        for repo in repos {
            let known = |resource| synced.contains(&(repo.id, resource));
            let reasons = archive_reasons(
                &Activity {
                    archived: repo.archived,
                    last_activity: repo.last_activity,
                    open_pull_requests: known(RepoResource::PullRequests)
                        .then(|| pulls.get(&repo.id).copied().unwrap_or(0)),
                    has_runs: known(RepoResource::Runs).then(|| with_runs.contains(&repo.id)),
                    open_alerts: alerts.get(&repo.id).copied().unwrap_or(0),
                },
                planning.months,
                now,
            );
            if reasons.is_empty() {
                continue;
            }
            let list = if planning.kept.contains(&repo.id) {
                &mut inventory.kept
            } else {
                &mut inventory.suggested
            };
            list.push(Candidate { repo, reasons });
        }
        Ok(inventory)
    }
}

pub struct SetRepoKept<'a, D, C, P> {
    pub data: &'a D,
    pub config: &'a C,
    pub state: &'a P,
}

impl<D: DataRepository, C: ConfigRepository, P: PlanningStore> SetRepoKept<'_, D, C, P> {
    /// # Errors
    ///
    /// Si el repositorio no se ve o no se puede guardar.
    pub async fn execute(&self, ctx: &Context, repo: RepoId, kept: bool) -> Result<(), AppError> {
        scope::repo(self.data, self.config, ctx, repo).await?;
        self.state
            .update_planning(ctx, |planning| {
                if kept {
                    planning.kept.insert(repo);
                } else {
                    planning.kept.remove(&repo);
                }
            })
            .await?;
        Ok(())
    }
}

pub struct SetInventoryMonths<'a, P> {
    pub state: &'a P,
}

impl<P: PlanningStore> SetInventoryMonths<'_, P> {
    /// Solo los plazos que se ofrecen.
    ///
    /// # Errors
    ///
    /// Si el plazo no es uno de ellos o no se puede guardar.
    pub async fn execute(&self, ctx: &Context, months: u16) -> Result<(), AppError> {
        if !MONTH_CHOICES.contains(&months) {
            return Err(AppError::NotFound);
        }
        self.state
            .update_planning(ctx, |planning| planning.months = months)
            .await?;
        Ok(())
    }
}
