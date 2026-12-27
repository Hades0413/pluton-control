//! CI en vivo: ejecuciones, trabajos y registro de un paso. Una pasada cada vez; el sondeo es de T5.

use std::collections::HashMap;
use std::time::Duration;

use pluton_domain::access::AccessState;
use pluton_domain::account::Account;
use pluton_domain::ci::{Job, Run, estimate_duration};
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::repo::Repo;
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    CiSource, Clock, ConfigRepository, DataRepository, FetchError, RepoResource, RepoUpdate,
    SecretError, SecretStore,
};
use crate::scope;
use crate::sync::{Recorder, Source, SourceFailure, set_access, stops_account, store};

/// Actualiza las ejecuciones y devuelve las que hay en caché.
pub struct WatchCi<'a, G, S, D, C, K> {
    pub ci: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedRun {
    pub repo: Repo,
    pub run: Run,
    /// `None` sin historial.
    pub estimate: Option<Duration>,
    /// Última vez que se confirmaron las ejecuciones de su repositorio.
    pub updated_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiSnapshot {
    /// Las más recientes primero.
    pub runs: Vec<WatchedRun>,
    pub keyring: Option<SecretError>,
    pub failures: Vec<SourceFailure>,
}

impl<G, S, D, C, K> WatchCi<'_, G, S, D, C, K>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    /// Con `only` se consultan solo esos repositorios. Una pasada parcial solo marca correcta la fuente de la cuenta
    /// si los datos de todos sus repositorios son posteriores al último fallo.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(
        &self,
        ctx: &Context,
        only: Option<&[RepoId]>,
    ) -> Result<CiSnapshot, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::accounts(self.data, ctx).await?;
        let repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let mut recorder = Recorder::new(self.data, self.clock, ctx).await?;
        let mut keyring = None;

        for mut account in accounts {
            let owned: Vec<&Repo> = repos
                .iter()
                .filter(|repo| repo.account_id == account.id)
                .collect();
            let targets: Vec<&Repo> = owned
                .iter()
                .copied()
                .filter(|repo| only.is_none_or(|ids| ids.contains(&repo.id)))
                .collect();
            if targets.is_empty() {
                continue;
            }
            let token = match keyring {
                Some(error) => Err(error),
                None => self.secrets.token(ctx, &account.owner).await,
            };
            let failure = match token {
                Ok(Some(token)) => self.refresh(ctx, &mut account, &targets, &token).await?,
                Ok(None) => {
                    set_access(self.data, ctx, &mut account, AccessState::Unauthorized).await?;
                    Some(SyncError::Unauthorized)
                }
                Err(error) => {
                    keyring = Some(error);
                    if error == SecretError::Locked {
                        set_access(self.data, ctx, &mut account, AccessState::KeyringLocked)
                            .await?;
                    }
                    Some(SyncError::Keyring)
                }
            };
            let source = Source {
                resource: RepoResource::Runs,
                failure,
                asked: targets.len(),
            };
            recorder.finish(account.id, &owned, &[source]).await?;
        }

        let updated: HashMap<RepoId, Timestamp> = self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .filter(|status| status.resource == RepoResource::Runs)
            .filter_map(|status| Some((status.repo, status.updated_at?)))
            .collect();
        let cached = self.data.runs(ctx).await?;
        let mut runs: Vec<WatchedRun> = cached
            .iter()
            .filter_map(|run| {
                let repo = repos.iter().find(|repo| repo.id == run.repo_id)?;
                Some(WatchedRun {
                    repo: repo.clone(),
                    run: run.clone(),
                    estimate: estimate_duration(&cached, run.repo_id, &run.workflow),
                    updated_at: updated.get(&run.repo_id).copied(),
                })
            })
            .collect();
        runs.sort_by_key(|watched| std::cmp::Reverse((watched.run.started_at, watched.run.id)));

        Ok(CiSnapshot {
            runs,
            keyring,
            failures: recorder.failures,
        })
    }

    async fn refresh(
        &self,
        ctx: &Context,
        account: &mut Account,
        repos: &[&Repo],
        token: &SecretString,
    ) -> Result<Option<SyncError>, AppError> {
        let mut failure = None;
        for &repo in repos {
            let fetched = self.ci.runs(repo, token).await.map(RepoUpdate::Runs);
            let now = self.clock.now();
            if let Some(error) =
                store(self.data, ctx, repo, RepoResource::Runs, fetched, now).await?
            {
                failure = Some(error);
                if stops_account(error) {
                    break;
                }
            }
        }
        if failure == Some(SyncError::Unauthorized) {
            set_access(self.data, ctx, account, AccessState::Unauthorized).await?;
        }
        Ok(failure)
    }
}

/// Trabajos y pasos de una ejecución.
pub struct GetRunDetail<'a, G, S, D, C, K> {
    pub ci: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDetail {
    pub repo: Repo,
    pub run: Run,
    pub estimate: Option<Duration>,
    pub jobs: Vec<Job>,
    pub jobs_updated_at: Option<Timestamp>,
    /// Si no se pudieron actualizar, `jobs` es lo que había en caché.
    pub refresh_error: Option<AppError>,
}

impl<G, S, D, C, K> GetRunDetail<'_, G, S, D, C, K>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    /// # Errors
    ///
    /// Si la ejecución no está en caché o su repositorio no es visible, o fallan la configuración o la caché.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
        run: RunId,
    ) -> Result<RunDetail, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let (repo, account) = scope::repo(self.data, ctx, &rules, repo).await?;
        let cached = self.data.runs(ctx).await?;
        let run = cached
            .iter()
            .find(|cached| cached.id == run && cached.repo_id == repo.id)
            .ok_or(AppError::NotFound)?
            .clone();
        let estimate = estimate_duration(&cached, repo.id, &run.workflow);

        let fetched = match scope::token(self.secrets, ctx, &account).await {
            Ok(token) => self
                .ci
                .jobs(&repo, run.id, &token)
                .await
                .map_err(AppError::from),
            Err(error) => Err(error),
        };
        let (jobs, jobs_updated_at, refresh_error) = match fetched {
            Ok(jobs) => {
                let now = self.clock.now();
                self.data.save_jobs(ctx, run.id, &jobs, now).await?;
                (jobs, Some(now), None)
            }
            Err(error) => {
                let cached = self.data.jobs(ctx, run.id).await?;
                (cached.jobs, cached.updated_at, Some(error))
            }
        };
        Ok(RunDetail {
            repo,
            run,
            estimate,
            jobs,
            jobs_updated_at,
            refresh_error,
        })
    }
}

/// Registro de un paso. Se entrega y se olvida: nunca pasa por la caché.
pub struct ReadStepLog<'a, G, S, D, C> {
    pub ci: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
}

#[derive(Clone, PartialEq, Eq)]
pub enum StepLog {
    Available(String),
    NoPermission,
    /// GitHub no lo ofrece: queda «Ver en GitHub».
    Unavailable,
}

/// El contenido de un registro puede ser sensible: no se imprime al depurar.
impl std::fmt::Debug for StepLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Available(_) => "Available(..)",
            Self::NoPermission => "NoPermission",
            Self::Unavailable => "Unavailable",
        })
    }
}

impl<G, S, D, C> ReadStepLog<'_, G, S, D, C>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// # Errors
    ///
    /// Si el repositorio no es visible, no hay token o falla la petición.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
        job: JobId,
        step: u32,
    ) -> Result<StepLog, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let (repo, account) = scope::repo(self.data, ctx, &rules, repo).await?;
        let token = scope::token(self.secrets, ctx, &account).await?;
        match self.ci.step_log(&repo, job, step, &token).await {
            Ok(log) => Ok(StepLog::Available(log)),
            Err(FetchError::NoPermission) => Ok(StepLog::NoPermission),
            Err(FetchError::Unavailable) => Ok(StepLog::Unavailable),
            Err(error) => Err(error.into()),
        }
    }
}
