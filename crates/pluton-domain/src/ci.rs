//! Ejecuciones de Actions, sus trabajos y pasos, y las reglas sobre ellas.

use std::collections::HashMap;
use std::time::Duration;

use crate::id::{JobId, RepoId, RunId};
use crate::link::GitHubUrl;
use crate::repo::{CiStatus, Repo};
use crate::time::Timestamp;

/// A partir de aquí una ejecución en marcha se avisa.
pub const LONG_RUN_WARNING: Duration = Duration::from_mins(20);

/// GitHub corta cualquier ejecución a los 35 días: una duración mayor no es real.
pub const MAX_RUN: Duration = Duration::from_hours(35 * 24);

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
    /// La primera línea del commit o el título del PR, ya tapada; vacía si no se sabe.
    pub title: String,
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
    /// Lo que tardó; `None` si no ha terminado o las fechas no encajan (un trabajo omitido puede acabar «antes»).
    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        duration_between(self.started_at?, self.ended_at?)
    }

    /// Paso que se está ejecutando ahora.
    #[must_use]
    pub fn current_step(&self) -> Option<&Step> {
        self.steps
            .iter()
            .find(|step| step.status == RunStatus::InProgress)
    }
}

impl Run {
    /// Dependabot buscando o preparando una actualización: no comprueba el código del repositorio.
    #[must_use]
    pub fn is_dependency_update(&self) -> bool {
        self.event == "dynamic" && self.actor == "dependabot[bot]"
    }

    /// Cuándo terminó, solo si da una duración creíble. GitHub solo ofrece `updated_at`, que también cambia al
    /// relanzar, al borrar los registros o cuando caducan: si no cae entre el inicio y el máximo de una ejecución (o
    /// coincide con el inicio, como en un flujo que no llegó a crear trabajos), no se sabe.
    #[must_use]
    pub fn reliable_end(&self) -> Option<Timestamp> {
        let ended_at = self.ended_at?;
        duration_between(self.started_at?, ended_at)
            .filter(|duration| !duration.is_zero())
            .map(|_| ended_at)
    }

    /// Tiempo en marcha, o duración total si ya terminó.
    #[must_use]
    pub fn elapsed(&self, now: Timestamp) -> Option<Duration> {
        let started_at = self.started_at?;
        let until = match self.status {
            RunStatus::Completed(_) => self.reliable_end()?,
            _ => now,
        };
        Some(until.since(started_at))
    }

    /// En marcha: desde cuándo cuenta como larga. Con esto quien la muestra puede avisar sin volver a preguntar.
    #[must_use]
    pub fn long_running_after(&self) -> Option<Timestamp> {
        let limit = i64::try_from(LONG_RUN_WARNING.as_secs()).ok()?;
        self.started_at
            .filter(|_| self.status == RunStatus::InProgress)
            .map(|at| Timestamp(at.0.saturating_add(limit + 1)))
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

/// De `from` a `to`, o `None` si va hacia atrás o pasa de [`MAX_RUN`].
#[must_use]
pub fn duration_between(from: Timestamp, to: Timestamp) -> Option<Duration> {
    (to >= from)
        .then(|| to.since(from))
        .filter(|&duration| duration <= MAX_RUN)
}

/// Las últimas ejecuciones correctas de un flujo: de la más reciente a la más antigua, nunca más de
/// [`ESTIMATE_SAMPLE`].
type Samples = Vec<(Timestamp, Duration)>;

/// Mediana de las últimas 10 ejecuciones correctas de cada flujo. Sin historial no hay estimación.
///
/// Una sola pasada sobre el historial: el coste crece en proporción a él.
#[must_use]
pub fn estimate_durations<'a>(
    history: impl IntoIterator<Item = &'a Run>,
) -> HashMap<(RepoId, &'a str), Duration> {
    let mut samples: HashMap<(RepoId, &str), Samples> = HashMap::new();
    for run in history {
        if run.status != RunStatus::Completed(Conclusion::Success) {
            continue;
        }
        let (Some(started_at), Some(ended_at)) = (run.started_at, run.reliable_end()) else {
            continue;
        };
        let sample = (started_at, ended_at.since(started_at));
        let kept = samples
            .entry((run.repo_id, run.workflow.as_str()))
            .or_insert_with(|| Vec::with_capacity(ESTIMATE_SAMPLE + 1));
        let at = kept.partition_point(|&newer| newer > sample);
        if at < ESTIMATE_SAMPLE {
            kept.insert(at, sample);
            kept.truncate(ESTIMATE_SAMPLE);
        }
    }
    samples
        .into_iter()
        .filter_map(|(flow, kept)| Some((flow, median(kept)?)))
        .collect()
}

fn median(mut samples: Samples) -> Option<Duration> {
    samples.sort_unstable_by_key(|&(_, duration)| duration);
    let upper = samples.get(samples.len() / 2)?.1;
    if samples.len() % 2 == 1 {
        return Some(upper);
    }
    let lower = samples.get(samples.len() / 2 - 1)?.1;
    Some((lower + upper) / 2)
}

/// La estimación de un solo flujo: ver [`estimate_durations`].
#[must_use]
pub fn estimate_duration<'a>(
    history: impl IntoIterator<Item = &'a Run>,
    repo_id: RepoId,
    workflow: &str,
) -> Option<Duration> {
    let flow = history
        .into_iter()
        .filter(|run| run.repo_id == repo_id && run.workflow == workflow);
    estimate_durations(flow).remove(&(repo_id, workflow))
}

/// Para cada flujo de la rama principal, su última ejecución con resultado (correcta o rota).
///
/// Se ignoran las ejecuciones de PR (la rama de un *fork* puede llamarse igual que la principal) y las actualizaciones
/// de Dependabot, que no son la CI del código.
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
        if !counts_for_default_branch(repo, run, conclusion) {
            continue;
        }
        let current = latest.entry(run.workflow.as_str()).or_insert(run);
        if (run.started_at, run.id) > (current.started_at, current.id) {
            *current = run;
        }
    }
    latest.into_values().collect()
}

/// Ejecución que dice si la rama principal está bien o rota.
fn counts_for_default_branch(repo: &Repo, run: &Run, conclusion: Conclusion) -> bool {
    (conclusion == Conclusion::Success || conclusion.is_broken())
        && run.repo_id == repo.id
        && run.branch == repo.default_branch
        && !run.event.starts_with("pull_request")
        && !run.is_dependency_update()
}

/// Cuándo empezó la racha actual de fallos del flujo en la rama principal: la primera ejecución fallida posterior a la
/// última correcta. `None` si en `runs` no hay ninguna correcta anterior (no se sabe dónde empezó) o si la última no
/// está rota.
#[must_use]
pub fn broken_since<'a>(
    repo: &Repo,
    runs: impl IntoIterator<Item = &'a Run>,
    workflow: &str,
) -> Option<Timestamp> {
    let mut flow: Vec<(&Run, bool)> = runs
        .into_iter()
        .filter(|run| run.workflow == workflow)
        .filter_map(|run| match run.status {
            RunStatus::Completed(conclusion)
                if counts_for_default_branch(repo, run, conclusion) =>
            {
                Some((run, conclusion.is_broken()))
            }
            _ => None,
        })
        .collect();
    flow.sort_unstable_by_key(|&(run, _)| std::cmp::Reverse((run.started_at, run.id)));
    let passed = flow.iter().position(|&(_, broken)| !broken)?;
    flow.get(..passed)?.last()?.0.started_at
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

#[cfg(test)]
mod duration_tests {
    use super::{Conclusion, MAX_RUN, Run, RunStatus};
    use crate::id::{RepoId, RunId};
    use crate::link::GitHubUrl;
    use crate::time::Timestamp;

    #[test]
    fn an_impossible_duration_is_unknown() {
        let mut run = Run {
            id: RunId(1),
            repo_id: RepoId(1),
            workflow: "ci".to_owned(),
            title: String::new(),
            branch: "main".to_owned(),
            sha: "a".to_owned(),
            event: "push".to_owned(),
            actor: "someone".to_owned(),
            status: RunStatus::Completed(Conclusion::Success),
            started_at: Some(Timestamp(1000)),
            ended_at: None,
            url: GitHubUrl::token_settings(),
        };
        let limit = i64::try_from(MAX_RUN.as_secs()).unwrap();
        // 90 días después: los registros caducaron y cambió `updated_at`.
        for (ended_at, expected) in [
            (1000 + 90 * 86_400 + 60, None),
            (1000 + limit + 1, None),
            (1000 + limit, Some(MAX_RUN.as_secs())),
            (1000, None),
            (999, None),
            (1060, Some(60)),
        ] {
            run.ended_at = Some(Timestamp(ended_at));
            let elapsed = run.elapsed(Timestamp(i64::MAX)).map(|d| d.as_secs());
            assert_eq!(elapsed, expected, "{ended_at}");
        }
    }
}
