use std::time::Duration;

use pluton_domain::ci::{Conclusion, Job, Run, RunStatus, RunnerOrigin, Step};
use pluton_domain::log::StepLog;
use pluton_domain::time::Timestamp;
use serde::Serialize;
use ts_rs::TS;

use crate::inbox::RepoRefDto;
use crate::insight::{AnnotationDto, DiagnosisDto, RunInfoDto};
use crate::sync::SyncErrorDto;

mirror_enum!(ConclusionDto as "Conclusion" from Conclusion {
    Success, Failure, Cancelled, Skipped, Neutral, TimedOut, ActionRequired, StartupFailure, Stale,
});
mirror_enum!(RunnerOriginDto as "RunnerOrigin" from RunnerOrigin { GitHubHosted, SelfHosted });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export, rename = "RunStatus")]
pub enum RunStatusDto {
    Queued,
    Waiting,
    InProgress,
    Completed { conclusion: ConclusionDto },
}

impl From<RunStatus> for RunStatusDto {
    fn from(status: RunStatus) -> Self {
        match status {
            RunStatus::Queued => Self::Queued,
            RunStatus::Waiting => Self::Waiting,
            RunStatus::InProgress => Self::InProgress,
            RunStatus::Completed(conclusion) => Self::Completed {
                conclusion: conclusion.into(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Run")]
pub struct RunDto {
    pub id: String,
    pub repo_id: String,
    pub workflow: String,
    /// Título del commit o del PR; vacío si no se sabe.
    pub title: String,
    pub branch: String,
    pub sha: String,
    pub event: String,
    pub actor: String,
    pub status: RunStatusDto,
    #[ts(type = "number | null")]
    pub started_at: Option<i64>,
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
    pub url: String,
    #[ts(type = "number | null")]
    pub elapsed_secs: Option<u64>,
    /// `null` sin historial.
    #[ts(type = "number | null")]
    pub estimated_secs: Option<u64>,
    pub long_running: bool,
    /// Instante a partir del cual cuenta como larga; `null` si no está en marcha.
    #[ts(type = "number | null")]
    pub long_running_after: Option<i64>,
    /// Cuándo se confirmó por última vez.
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
}

impl RunDto {
    /// `estimate` es el resultado de [`pluton_domain::ci::estimate_duration`].
    #[must_use]
    pub fn new(
        run: Run,
        estimate: Option<Duration>,
        updated_at: Option<Timestamp>,
        now: Timestamp,
    ) -> Self {
        let ended_at = run.reliable_end();
        let elapsed_secs = run.elapsed(now).map(|elapsed| elapsed.as_secs());
        let long_running = run.is_running_long(now);
        let long_running_after = run.long_running_after().map(|at| at.0);
        Self {
            id: run.id.0.to_string(),
            repo_id: run.repo_id.0.to_string(),
            workflow: run.workflow,
            title: run.title,
            branch: run.branch,
            sha: run.sha,
            event: run.event,
            actor: run.actor,
            status: run.status.into(),
            started_at: run.started_at.map(|at| at.0),
            ended_at: ended_at.map(|at| at.0),
            url: run.url.into_string(),
            elapsed_secs,
            estimated_secs: estimate.map(|duration| duration.as_secs()),
            long_running,
            long_running_after,
            updated_at: updated_at.map(|at| at.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Step")]
pub struct StepDto {
    pub number: u32,
    pub name: String,
    pub status: RunStatusDto,
    #[ts(type = "number | null")]
    pub started_at: Option<i64>,
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
}

impl From<Step> for StepDto {
    fn from(step: Step) -> Self {
        Self {
            number: step.number,
            name: step.name,
            status: step.status.into(),
            started_at: step.started_at.map(|at| at.0),
            ended_at: step.ended_at.map(|at| at.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Job")]
pub struct JobDto {
    pub id: String,
    pub run_id: String,
    pub name: String,
    pub origin: RunnerOriginDto,
    pub runner: Option<String>,
    pub status: RunStatusDto,
    #[ts(type = "number | null")]
    pub started_at: Option<i64>,
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
    pub current_step: Option<u32>,
    pub steps: Vec<StepDto>,
    /// `null` sin terminar o si las fechas no encajan.
    #[ts(type = "number | null")]
    pub duration_secs: Option<u64>,
    /// Trabajos de los que depende. Solo en el detalle y con `graphAvailable`.
    pub needs: Vec<String>,
}

impl From<Job> for JobDto {
    fn from(job: Job) -> Self {
        let current_step = job.current_step().map(|step| step.number);
        let duration_secs = job.duration().map(|duration| duration.as_secs());
        Self {
            duration_secs,
            needs: Vec::new(),
            id: job.id.0.to_string(),
            run_id: job.run_id.0.to_string(),
            name: job.name,
            origin: job.origin.into(),
            runner: job.runner,
            status: job.status.into(),
            started_at: job.started_at.map(|at| at.0),
            ended_at: job.ended_at.map(|at| at.0),
            current_step,
            steps: job.steps.into_iter().map(Into::into).collect(),
        }
    }
}

/// Una ejecución con sus trabajos y pasos, como la recibe quien la está mirando.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RunDetail")]
pub struct RunDetailDto {
    pub repo: RepoRefDto,
    pub run: RunDto,
    pub jobs: Vec<JobDto>,
    /// Cuándo se leyeron los trabajos; `null` si nunca.
    #[ts(type = "number | null")]
    pub jobs_updated_at: Option<i64>,
    /// Por qué no se han podido actualizar: `jobs` es lo que había en caché.
    pub error: Option<SyncErrorDto>,
    /// No habrá más actualizaciones.
    pub finished: bool,
    /// `null` si no se han podido leer los datos de la ejecución.
    pub info: Option<RunInfoDto>,
    pub annotations: Vec<AnnotationDto>,
    /// Falso si GitHub no deja leer los avisos (permiso «Checks»).
    pub annotations_available: bool,
    /// Solo en una ejecución fallida sin ningún trabajo.
    pub diagnosis: Option<DiagnosisDto>,
    /// Si `needs` de los trabajos vale para dibujar el flujo.
    pub graph_available: bool,
}

/// Registro de un paso, ya sin secuencias de terminal. Se muestra como texto, nunca como HTML, y no se guarda.
#[derive(Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "StepLog")]
pub enum StepLogDto {
    Available {
        text: String,
        /// Se muestra solo el final.
        truncated: bool,
        /// Es el registro del trabajo entero, no solo del paso.
        whole_job: bool,
    },
    /// El paso o el trabajo siguen en marcha.
    NotYet,
    NoPermission,
    Unavailable,
}

impl From<StepLog> for StepLogDto {
    fn from(log: StepLog) -> Self {
        match log {
            StepLog::Available { log, whole_job } => Self::Available {
                text: log.text,
                truncated: log.truncated,
                whole_job,
            },
            StepLog::NotYet => Self::NotYet,
            StepLog::NoPermission => Self::NoPermission,
            StepLog::Unavailable => Self::Unavailable,
        }
    }
}

/// El contenido de un registro puede ser sensible: no se imprime al depurar.
impl std::fmt::Debug for StepLogDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Available { .. } => "Available(..)",
            Self::NotYet => "NotYet",
            Self::NoPermission => "NoPermission",
            Self::Unavailable => "Unavailable",
        })
    }
}
