//! Las vistas completas, montadas con los casos de uso. La CLI y el escritorio comparten este montaje para que digan lo
//! mismo. Solo leen la caché: ni red ni llavero.

use std::collections::HashSet;
use std::time::Duration;

use pluton_application::ports::{
    CachedJobs, CiSource, Clock, ConfigRepository, DataRepository, SecretStore, TriageStore,
};
use pluton_application::{
    AppError, Context, DataStatus, GetTodayInbox, ListDeployments, ListPullRequests,
    ListRepoHealth, WatchCi, WatchedRun,
};
use pluton_domain::ci::RunStatus;
use pluton_domain::sync::Resource;
use pluton_domain::time::Timestamp;

use crate::{
    CiReportDto, CiRunDto, DataGapDto, DataStatusDto, PullItemDto, PullsReportDto,
    RepoDeploymentsDto, RepoDto, RepoReportDto, ReposReportDto, RunDto, TodayDto, TodayReportDto,
};

/// A partir de esta antigüedad los datos se consideran caducados: la cadencia más lenta y un margen para
/// repartir en tandas lo que vence a la vez.
pub const STALE_SECS: i64 = 75 * 60;
const MAX_AGE: Duration = Duration::from_secs(STALE_SECS.unsigned_abs());

/// Fuentes de las que depende cada vista.
pub const REPO_VIEW: [Resource; 5] = [
    Resource::Repos,
    Resource::DependabotAlerts,
    Resource::SecretAlerts,
    Resource::PullRequests,
    Resource::Runs,
];
pub const PULLS_VIEW: [Resource; 3] = [Resource::Repos, Resource::PullRequests, Resource::Runs];
pub const CI_VIEW: [Resource; 3] = [Resource::Repos, Resource::Runs, Resource::Deployments];

impl DataStatusDto {
    #[must_use]
    pub fn new(status: &DataStatus, now: Timestamp) -> Self {
        Self {
            generated_at: now.0,
            updated_at: status.updated_at().map(|at| at.0),
            complete: status.is_complete(),
            pending_repos: u32::try_from(status.pending_repos).unwrap_or(u32::MAX),
            gaps: status
                .gaps
                .iter()
                .map(|gap| DataGapDto {
                    resource: gap.resource.into(),
                    reason: gap.reason.into(),
                    repos: u32::try_from(gap.repos).unwrap_or(u32::MAX),
                })
                .collect(),
            hidden_owners: u32::try_from(status.hidden_owners).unwrap_or(u32::MAX),
            sources: status.sources.iter().copied().map(Into::into).collect(),
        }
    }
}

/// La bandeja «Hoy».
///
/// # Errors
///
/// Si fallan la configuración o la caché.
pub async fn today_report<D, C, K, T>(
    data: &D,
    config: &C,
    clock: &K,
    triage: &T,
    ctx: &Context,
    status: DataStatusDto,
) -> Result<TodayReportDto, AppError>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    T: TriageStore,
{
    let inbox = GetTodayInbox {
        data,
        config,
        clock,
        triage,
    }
    .execute(ctx, MAX_AGE)
    .await?;
    let today = TodayDto::new(inbox.items, &inbox.sources, clock.now(), MAX_AGE);
    let postponed = inbox.postponed.into_iter().map(Into::into).collect();
    Ok(TodayReportDto::new(
        today,
        status,
        postponed,
        inbox.triage_readable,
    ))
}

/// La salud de cada repositorio, con sus etiquetas.
///
/// # Errors
///
/// Si fallan la configuración o la caché.
pub async fn repos_report<D, C>(
    data: &D,
    config: &C,
    ctx: &Context,
    status: DataStatusDto,
) -> Result<ReposReportDto, AppError>
where
    D: DataRepository,
    C: ConfigRepository,
{
    let rules = config.label_rules(ctx).await?;
    let repos = ListRepoHealth { data, config }
        .execute(ctx)
        .await?
        .into_iter()
        .map(|overview| RepoReportDto {
            repo: RepoDto::new(overview.repo, &rules),
            health: overview.health.into(),
        })
        .collect();
    Ok(ReposReportDto {
        repos,
        data: status,
    })
}

/// Los PR abiertos, sin pedir nada.
///
/// # Errors
///
/// Si fallan la configuración o la caché.
pub async fn pulls_report<D, C>(
    data: &D,
    config: &C,
    ctx: &Context,
    status: DataStatusDto,
) -> Result<PullsReportDto, AppError>
where
    D: DataRepository,
    C: ConfigRepository,
{
    let items = ListPullRequests { data, config }
        .execute(ctx)
        .await?
        .into_iter()
        .map(|open| PullItemDto::new(&open.repo, open.pull, open.ci))
        .collect();
    Ok(PullsReportDto {
        items,
        data: status,
    })
}

/// Las ejecuciones en caché, sin pedir nada.
///
/// # Errors
///
/// Si fallan la configuración o la caché.
pub async fn cached_runs<G, S, D, C, K>(
    ci: &G,
    secrets: &S,
    data: &D,
    config: &C,
    clock: &K,
    ctx: &Context,
) -> Result<Vec<WatchedRun>, AppError>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    // Sin repositorios que pedir solo lee la caché.
    let snapshot = WatchCi {
        ci,
        secrets,
        data,
        config,
        clock,
    }
    .execute(ctx, Some(&[]))
    .await?;
    Ok(snapshot.runs)
}

/// Lo que está en marcha, la última ejecución de cada flujo y los despliegues.
///
/// # Errors
///
/// Si fallan la configuración o la caché.
pub async fn ci_report<G, S, D, C, K>(
    ci: &G,
    secrets: &S,
    data: &D,
    config: &C,
    clock: &K,
    ctx: &Context,
    status: DataStatusDto,
) -> Result<CiReportDto, AppError>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let now = clock.now();
    let mut latest = HashSet::new();
    let shown = cached_runs(ci, secrets, data, config, clock, ctx)
        .await?
        .into_iter()
        // Vienen de la más reciente a la más antigua: la primera de cada flujo es la última.
        .filter(|watched| {
            let newest = latest.insert((watched.repo.id, watched.run.workflow.clone()));
            newest || !matches!(watched.run.status, RunStatus::Completed(_))
        });
    let mut runs = Vec::new();
    for watched in shown {
        let jobs = if watched.run.status == RunStatus::InProgress {
            data.jobs(ctx, watched.run.id).await?
        } else {
            CachedJobs::default()
        };
        runs.push(CiRunDto {
            repo: (&watched.repo).into(),
            run: RunDto::new(watched.run, watched.estimate, watched.updated_at, now),
            jobs: jobs.jobs.into_iter().map(Into::into).collect(),
            jobs_updated_at: jobs.updated_at.map(|at| at.0),
        });
    }
    let deployments = ListDeployments { data, config }
        .execute(ctx)
        .await?
        .into_iter()
        .map(|found| {
            RepoDeploymentsDto::new((&found.repo).into(), found.environments, found.updated_at)
        })
        .collect();
    Ok(CiReportDto {
        runs,
        deployments,
        data: status,
    })
}
