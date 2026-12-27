//! Ejecuciones de Actions, sus trabajos y pasos, y las reglas sobre ellas.

use std::collections::HashMap;
use std::time::Duration;

use crate::id::{JobId, RepoId, RunId};
use crate::link::GitHubUrl;
use crate::repo::{CiStatus, Repo};
use crate::time::Timestamp;

/// A partir de aquí una ejecución en marcha se avisa.
pub const LONG_RUN_WARNING: Duration = Duration::from_mins(20);

/// Cuántas ejecuciones correctas se usan para estimar.
const ESTIMATE_SAMPLE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conclusion {
    Success,
    Failure,
    Cancelled,
    Skipped,
    Neutral,
    TimedOut,
    ActionRequired,
    StartupFailure,
    Stale,
}

impl Conclusion {
    /// Deja la rama rota.
    #[must_use]
    pub fn is_broken(self) -> bool {
        matches!(self, Self::Failure | Self::TimedOut | Self::StartupFailure)
    }
}

/// Solo una ejecución terminada tiene conclusión.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Queued,
    Waiting,
    InProgress,
    Completed(Conclusion),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: RunId,
    pub repo_id: RepoId,
    pub workflow: String,
    pub branch: String,
    pub sha: String,
    pub event: String,
    pub actor: String,
    pub status: RunStatus,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub url: GitHubUrl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerOrigin {
    GitHubHosted,
    SelfHosted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub number: u32,
    pub name: String,
    pub status: RunStatus,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: JobId,
    pub run_id: RunId,
    pub name: String,
    pub origin: RunnerOrigin,
    pub runner: Option<String>,
    pub status: RunStatus,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub steps: Vec<Step>,
}

impl Job {
    /// Paso que se está ejecutando ahora.
    #[must_use]
    pub fn current_step(&self) -> Option<&Step> {
        self.steps
            .iter()
            .find(|step| step.status == RunStatus::InProgress)
    }
}

impl Run {
    /// Tiempo en marcha, o duración total si ya terminó.
    #[must_use]
    pub fn elapsed(&self, now: Timestamp) -> Option<Duration> {
        let started_at = self.started_at?;
        let until = match self.status {
            RunStatus::Completed(_) => self.ended_at?,
            _ => now,
        };
        Some(until.since(started_at))
    }

    /// En marcha y por encima de 20 minutos.
    #[must_use]
    pub fn is_running_long(&self, now: Timestamp) -> bool {
        self.status == RunStatus::InProgress
            && self
                .elapsed(now)
                .is_some_and(|elapsed| elapsed > LONG_RUN_WARNING)
    }
}

/// Mediana de las últimas 10 ejecuciones correctas del mismo flujo. Sin historial no hay estimación.
#[must_use]
pub fn estimate_duration<'a>(
    history: impl IntoIterator<Item = &'a Run>,
    repo_id: RepoId,
    workflow: &str,
) -> Option<Duration> {
    let mut samples: Vec<(Timestamp, Duration)> = history
        .into_iter()
        .filter(|run| {
            run.repo_id == repo_id
                && run.workflow == workflow
                && run.status == RunStatus::Completed(Conclusion::Success)
        })
        .filter_map(|run| {
            let (started_at, ended_at) = (run.started_at?, run.ended_at?);
            Some((started_at, ended_at.since(started_at)))
        })
        .collect();
    samples.sort_unstable_by(|a, b| b.cmp(a));
    samples.truncate(ESTIMATE_SAMPLE);
    samples.sort_unstable_by_key(|&(_, duration)| duration);

    let upper = samples.get(samples.len() / 2)?.1;
    if samples.len() % 2 == 1 {
        return Some(upper);
    }
    let lower = samples.get(samples.len() / 2 - 1)?.1;
    Some((lower + upper) / 2)
}

/// Para cada flujo de la rama principal, su última ejecución con resultado (correcta o rota).
///
/// Se ignoran las ejecuciones de PR: la rama de un *fork* puede llamarse igual que la principal.
#[must_use]
pub fn latest_default_branch_runs<'a>(
    repo: &Repo,
    runs: impl IntoIterator<Item = &'a Run>,
) -> Vec<&'a Run> {
    let mut latest: HashMap<&str, &Run> = HashMap::new();
    for run in runs {
        let RunStatus::Completed(conclusion) = run.status else {
            continue;
        };
        let decisive = conclusion == Conclusion::Success || conclusion.is_broken();
        if !decisive
            || run.repo_id != repo.id
            || run.branch != repo.default_branch
            || run.event.starts_with("pull_request")
        {
            continue;
        }
        let current = latest.entry(run.workflow.as_str()).or_insert(run);
        if (run.started_at, run.id) > (current.started_at, current.id) {
            *current = run;
        }
    }
    latest.into_values().collect()
}

/// Estado de la CI de la rama principal.
#[must_use]
pub fn default_branch_status<'a>(repo: &Repo, runs: impl IntoIterator<Item = &'a Run>) -> CiStatus {
    let latest = latest_default_branch_runs(repo, runs);
    if latest.is_empty() {
        CiStatus::NoRuns
    } else if latest
        .iter()
        .any(|run| matches!(run.status, RunStatus::Completed(conclusion) if conclusion.is_broken()))
    {
        CiStatus::Broken
    } else {
        CiStatus::Passing
    }
}
