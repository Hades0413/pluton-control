//! CI en vivo: ejecuciones, trabajos y registro de un paso. Una pasada cada vez; el sondeo es de T5.

use std::collections::HashMap;
use std::time::Duration;

use pluton_domain::access::AccessState;
use pluton_domain::account::Account;
use pluton_domain::ci::{Job, Run, RunStatus, estimate_duration, estimate_durations};
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::log::{LogTail, StepLog, sanitize};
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
use crate::sync::{Recorder, SourceFailure, set_access, stops_account, store};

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
    /// Con `only` se consultan solo esos repositorios. La fuente de la cuenta sigue con error mientras alguno de sus
    /// repositorios tenga un fallo sin resolver.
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
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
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
            // Sin token no se lee ninguno.
            let mut unread = targets.as_slice();
            let failure = match token {
                Ok(Some(token)) => {
                    let failure;
                    (failure, unread) = self.refresh(ctx, &mut account, &targets, &token).await?;
                    failure
                }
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
            if let Some(error) = failure {
                let unread: Vec<_> = unread
                    .iter()
                    .map(|repo| (repo.id, RepoResource::Runs))
                    .collect();
                recorder.pending(&unread, error).await?;
            }
            recorder
                .finish(account.id, &owned, RepoResource::Runs, failure)
                .await?;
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
        // Una sola pasada por el historial: calcularlo ejecución a ejecución crecería con su cuadrado.
        let estimates = estimate_durations(&cached);
        let visible: HashMap<RepoId, &Repo> = repos.iter().map(|repo| (repo.id, repo)).collect();
        let mut runs: Vec<WatchedRun> = cached
            .iter()
            .filter_map(|run| {
                let repo = *visible.get(&run.repo_id)?;
                Some(WatchedRun {
                    repo: repo.clone(),
                    run: run.clone(),
                    estimate: estimates
                        .get(&(run.repo_id, run.workflow.as_str()))
                        .copied(),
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

    /// Devuelve el fallo y los repositorios que se han quedado sin intentar por él.
    async fn refresh<'r>(
        &self,
        ctx: &Context,
        account: &mut Account,
        repos: &'r [&'r Repo],
        token: &SecretString,
    ) -> Result<(Option<SyncError>, &'r [&'r Repo]), AppError> {
        let mut failure = None;
        let mut left = repos;
        while let [repo, rest @ ..] = left {
            left = rest;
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
        Ok((failure, left))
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

/// Una ejecución que se puede ver, con lo que hace falta para pedir sus trabajos.
#[derive(Debug, Clone)]
pub(crate) struct Loaded {
    repo: Repo,
    pub(crate) account: Account,
    pub(crate) run: Run,
    estimate: Option<Duration>,
}

impl Loaded {
    pub(crate) fn has_ended(&self) -> bool {
        matches!(self.run.status, RunStatus::Completed(_))
    }

    fn detail(
        self,
        jobs: Vec<Job>,
        jobs_updated_at: Option<Timestamp>,
        refresh_error: Option<AppError>,
    ) -> RunDetail {
        let mut run = self.run;
        if let Some(ended_at) = finished_at(&run, &jobs) {
            run.ended_at = Some(ended_at);
        }
        RunDetail {
            repo: self.repo,
            run,
            estimate: self.estimate,
            jobs,
            jobs_updated_at,
            refresh_error,
        }
    }
}

/// Con los trabajos delante se sabe cuándo acabó de verdad: cuando lo hizo el último.
fn finished_at(run: &Run, jobs: &[Job]) -> Option<Timestamp> {
    let done = matches!(run.status, RunStatus::Completed(_))
        && jobs
            .iter()
            .all(|job| matches!(job.status, RunStatus::Completed(_)));
    jobs.iter()
        .filter_map(|job| job.ended_at)
        .max()
        .filter(|_| done)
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
        let loaded = self.load(ctx, repo, run).await?;
        self.refresh(ctx, loaded).await
    }

    /// Solo caché: ni red ni llavero.
    pub(crate) async fn load(
        &self,
        ctx: &Context,
        repo: RepoId,
        run: RunId,
    ) -> Result<Loaded, AppError> {
        let (repo, account) = scope::repo(self.data, self.config, ctx, repo).await?;
        let history = self.data.repo_runs(ctx, repo.id).await?;
        let run = history
            .iter()
            .find(|cached| cached.id == run)
            .ok_or(AppError::NotFound)?
            .clone();
        let estimate = estimate_duration(&history, repo.id, &run.workflow);
        Ok(Loaded {
            repo,
            account,
            run,
            estimate,
        })
    }

    /// Pide los trabajos; si no se puede, entrega los de la caché con el motivo.
    pub(crate) async fn refresh(
        &self,
        ctx: &Context,
        loaded: Loaded,
    ) -> Result<RunDetail, AppError> {
        let fetched = match scope::token(self.secrets, ctx, &loaded.account).await {
            Ok(token) => self
                .ci
                .jobs(&loaded.repo, loaded.run.id, &token)
                .await
                .map_err(AppError::from),
            Err(error) => Err(error),
        };
        match fetched {
            Ok(jobs) => {
                let now = self.clock.now();
                self.data.save_jobs(ctx, loaded.run.id, &jobs, now).await?;
                Ok(loaded.detail(jobs, Some(now), None))
            }
            Err(error) => self.cached(ctx, loaded, error).await,
        }
    }

    /// Los trabajos de la caché, con el motivo por el que no se han actualizado.
    pub(crate) async fn cached(
        &self,
        ctx: &Context,
        loaded: Loaded,
        reason: AppError,
    ) -> Result<RunDetail, AppError> {
        let cached = self.data.jobs(ctx, loaded.run.id).await?;
        Ok(loaded.detail(cached.jobs, cached.updated_at, Some(reason)))
    }
}

/// Registro de un paso. Se entrega y se olvida: nunca pasa por la caché.
pub struct ReadStepLog<'a, G, S, D, C> {
    pub ci: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
}

/// Dónde está un paso dentro de una ejecución.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepRef {
    pub repo: RepoId,
    pub run: RunId,
    pub job: JobId,
    pub step: u32,
}

/// El texto ya limpio de secuencias de terminal y controles: ninguna vista recibe el original.
fn clean_log(log: &LogTail, whole_job: bool) -> StepLog {
    StepLog::Available {
        log: LogTail {
            text: sanitize(&log.text),
            truncated: log.truncated,
        },
        whole_job,
    }
}

impl<G, S, D, C> ReadStepLog<'_, G, S, D, C>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// Si GitHub no tiene el registro del paso, depende de cómo va su trabajo según la caché: en marcha es «todavía
    /// no»; terminado, se entrega el del trabajo entero.
    ///
    /// # Errors
    ///
    /// Si el repositorio no es visible, no hay token o falla la petición.
    pub async fn execute(&self, ctx: &Context, wanted: StepRef) -> Result<StepLog, AppError> {
        let (repo, account) = scope::repo(self.data, self.config, ctx, wanted.repo).await?;
        let token = scope::token(self.secrets, ctx, &account).await?;
        let answer = self
            .ci
            .step_log(&repo, wanted.job, wanted.step, &token)
            .await;
        match answer {
            Ok(log) => return Ok(clean_log(&log, false)),
            Err(FetchError::Unavailable) => {}
            Err(FetchError::NoPermission) => return Ok(StepLog::NoPermission),
            Err(error) => return Err(error.into()),
        }

        // La ejecución tiene que ser de este repositorio.
        let runs = self.data.repo_runs(ctx, repo.id).await?;
        if !runs.iter().any(|run| run.id == wanted.run) {
            return Ok(StepLog::Unavailable);
        }
        let cached = self.data.jobs(ctx, wanted.run).await?;
        let Some(job) = cached.jobs.iter().find(|job| job.id == wanted.job) else {
            return Ok(StepLog::Unavailable);
        };
        if !matches!(job.status, RunStatus::Completed(_)) {
            return Ok(StepLog::NotYet);
        }
        match self.ci.job_log(&repo, wanted.job, &token).await {
            Ok(log) => Ok(clean_log(&log, true)),
            Err(FetchError::Unavailable) => Ok(StepLog::Unavailable),
            Err(FetchError::NoPermission) => Ok(StepLog::NoPermission),
            Err(error) => Err(error.into()),
        }
    }
}
