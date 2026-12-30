//! El detalle ampliado de una ejecución, el archivo de su flujo, su historial y el grafo de ramas. Los textos de
//! terceros llegan ya tapados y se muestran como texto, nunca como HTML.

use std::time::Duration;

use pluton_domain::graph::{BranchGraph, GraphBranch, GraphCommit};
use pluton_domain::insight::{
    Annotation, AnnotationLevel, Diagnosis, HistoryRun, RunHistory, RunInfo, RunInsight,
    WorkflowFile,
};
use pluton_domain::repo::Repo;
use pluton_domain::time::Timestamp;
use serde::Serialize;
use ts_rs::TS;

use crate::ci::{RunDetailDto, RunDto, RunStatusDto};
use crate::detail::{CodeLineDto, CommitCiDto, NoCodeDto};
use crate::inbox::RepoRefDto;

mirror_enum!(AnnotationLevelDto as "AnnotationLevel" from AnnotationLevel { Failure, Warning, Notice });

/// Dirección dentro del repositorio; `tail` solo lleva números, identificadores de Git y rutas ya comprobadas.
fn web(repo: &Repo, tail: &str) -> String {
    format!("https://github.com/{}/{}/{tail}", repo.owner, repo.name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullRequestRef")]
pub struct PullRequestRefDto {
    pub number: u32,
    pub url: String,
}

fn pull_ref(repo: &Repo, number: u32) -> PullRequestRefDto {
    PullRequestRefDto {
        number,
        url: web(repo, &format!("pull/{number}")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RunInfo")]
pub struct RunInfoDto {
    pub title: String,
    pub number: u32,
    pub attempt: u32,
    pub workflow_path: Option<String>,
    pub commit_message: Option<String>,
    pub author: Option<String>,
    pub commit_url: String,
    pub pull_request: Option<PullRequestRefDto>,
}

impl RunInfoDto {
    fn new(repo: &Repo, info: RunInfo) -> Self {
        Self {
            commit_url: web(repo, &format!("commit/{}", info.sha)),
            pull_request: info.pull_request.map(|number| pull_ref(repo, number)),
            title: info.title,
            number: info.number,
            attempt: info.attempt,
            workflow_path: info.workflow_path,
            commit_message: info.commit_message,
            author: info.author,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Annotation")]
pub struct AnnotationDto {
    pub job_id: String,
    pub level: AnnotationLevelDto,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub message: String,
}

impl From<Annotation> for AnnotationDto {
    fn from(annotation: Annotation) -> Self {
        Self {
            job_id: annotation.job.0.to_string(),
            level: annotation.level.into(),
            path: annotation.path,
            line: annotation.line,
            message: annotation.message,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "Diagnosis")]
pub enum DiagnosisDto {
    InvalidWorkflow {
        path: String,
        line: Option<u32>,
        message: String,
    },
    NeverStarted {
        path: String,
    },
}

impl From<Diagnosis> for DiagnosisDto {
    fn from(diagnosis: Diagnosis) -> Self {
        match diagnosis {
            Diagnosis::InvalidWorkflow {
                path,
                line,
                message,
            } => Self::InvalidWorkflow {
                path,
                line,
                message,
            },
            Diagnosis::NeverStarted { path } => Self::NeverStarted { path },
        }
    }
}

impl RunDetailDto {
    #[must_use]
    pub fn new(
        detail: pluton_application::RunDetail,
        insight: RunInsight,
        finished: bool,
        now: Timestamp,
    ) -> Self {
        let repo = detail.repo;
        let mut needs = insight.needs;
        let graph_available = needs.is_some();
        let jobs = detail
            .jobs
            .into_iter()
            .map(|job| {
                let wanted = needs.as_mut().and_then(|needs| needs.remove(&job.id));
                let mut job = crate::ci::JobDto::from(job);
                job.needs = wanted
                    .into_iter()
                    .flatten()
                    .map(|id| id.0.to_string())
                    .collect();
                job
            })
            .collect();
        Self {
            repo: (&repo).into(),
            run: RunDto::new(detail.run, detail.estimate, None, now),
            jobs,
            jobs_updated_at: detail.jobs_updated_at.map(|at| at.0),
            error: detail
                .refresh_error
                .and_then(pluton_application::AppError::sync_error)
                .map(Into::into),
            finished,
            info: insight.info.map(|info| RunInfoDto::new(&repo, info)),
            annotations: insight.annotations.into_iter().map(Into::into).collect(),
            annotations_available: insight.annotations_available,
            diagnosis: insight.diagnosis.map(Into::into),
            graph_available,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "WorkflowFile")]
pub struct WorkflowFileDto {
    pub path: String,
    pub commit: String,
    pub url: String,
    /// Las rutas que se pueden pedir: la del flujo (la primera) y las de los locales que llama.
    pub paths: Vec<String>,
    /// Vacío si `withheld` dice por qué no se enseña.
    pub lines: Vec<CodeLineDto>,
    pub withheld: Option<NoCodeDto>,
    pub diagnosis_line: Option<u32>,
}

impl WorkflowFileDto {
    #[must_use]
    pub fn new(repo: &Repo, file: WorkflowFile) -> Self {
        let (lines, withheld) = match file.content {
            Ok(lines) => (lines, None),
            Err(reason) => (Vec::new(), Some(reason.into())),
        };
        Self {
            url: web(repo, &format!("blob/{}/{}", file.commit, file.path)),
            path: file.path,
            commit: file.commit,
            paths: file.paths,
            lines: lines.into_iter().map(Into::into).collect(),
            withheld,
            diagnosis_line: file.diagnosis_line,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "HistoryRun")]
pub struct HistoryRunDto {
    pub run_id: String,
    pub status: RunStatusDto,
    pub title: String,
    pub sha: String,
    #[ts(type = "number | null")]
    pub started_at: Option<i64>,
    #[ts(type = "number | null")]
    pub duration_secs: Option<u64>,
    pub url: String,
}

impl HistoryRunDto {
    fn new(repo: &Repo, run: HistoryRun) -> Self {
        Self {
            url: web(repo, &format!("actions/runs/{}", run.run.0)),
            run_id: run.run.0.to_string(),
            status: run.status.into(),
            title: run.title,
            sha: run.sha,
            started_at: run.started_at.map(|at| at.0),
            duration_secs: run.duration.map(|duration: Duration| duration.as_secs()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RunHistory")]
pub struct RunHistoryDto {
    /// Las más recientes primero.
    pub runs: Vec<HistoryRunDto>,
    /// Los dos, o ninguno: solo si la rama está rota y se sabe desde cuándo.
    pub last_good: Option<HistoryRunDto>,
    pub first_bad: Option<HistoryRunDto>,
    pub compare_url: Option<String>,
}

impl RunHistoryDto {
    #[must_use]
    pub fn new(repo: &Repo, history: RunHistory) -> Self {
        let compare_url = history
            .streak
            .as_ref()
            .filter(|(good, bad)| good.sha != bad.sha)
            .map(|(good, bad)| web(repo, &format!("compare/{}...{}", good.sha, bad.sha)));
        let (last_good, first_bad) = history
            .streak
            .map(|(good, bad)| {
                (
                    HistoryRunDto::new(repo, good),
                    HistoryRunDto::new(repo, bad),
                )
            })
            .unzip();
        Self {
            runs: history
                .runs
                .into_iter()
                .map(|run| HistoryRunDto::new(repo, run))
                .collect(),
            last_good,
            first_bad,
            compare_url,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GraphBranch")]
pub struct GraphBranchDto {
    pub name: String,
    pub sha: String,
    pub is_default: bool,
    pub protected: Option<bool>,
    pub pull_request: Option<PullRequestRefDto>,
    /// Commits que la principal no tiene; `null` si no se sabe.
    pub ahead: Option<u32>,
    /// Commits de la principal que le faltan; `null` si no se sabe.
    pub behind: Option<u32>,
}

impl GraphBranchDto {
    fn new(repo: &Repo, branch: GraphBranch) -> Self {
        Self {
            pull_request: branch.pull_request.map(|number| pull_ref(repo, number)),
            name: branch.name,
            sha: branch.sha,
            is_default: branch.is_default,
            protected: branch.protected,
            ahead: branch.ahead,
            behind: branch.behind,
        }
    }
}

/// El estado de la CI de un commit según la caché, y la ejecución que mejor lo explica.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CommitRun")]
pub struct CommitRunDto {
    pub status: CommitCiDto,
    pub run_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GraphCommit")]
pub struct GraphCommitDto {
    pub sha: String,
    pub parents: Vec<String>,
    /// Primera línea del mensaje.
    pub message: String,
    pub author: Option<String>,
    #[ts(type = "number | null")]
    pub date: Option<i64>,
    /// Ramas que apuntan a él.
    pub branches: Vec<String>,
    /// Etiquetas (versiones) que apuntan a él.
    pub tags: Vec<String>,
    pub pull_request: Option<PullRequestRefDto>,
    pub ci: Option<CommitRunDto>,
    pub url: String,
}

impl GraphCommitDto {
    fn new(repo: &Repo, graph: GraphCommit) -> Self {
        let commit = graph.commit;
        Self {
            url: web(repo, &format!("commit/{}", commit.sha)),
            sha: commit.sha,
            parents: commit.parents,
            message: commit.message,
            author: commit.author,
            date: commit.date.map(|at| at.0),
            branches: graph.branches,
            tags: graph.tags,
            pull_request: graph.pull_request.map(|number| pull_ref(repo, number)),
            ci: graph.ci.map(|(status, run)| CommitRunDto {
                status: status.into(),
                run_id: run.0.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BranchGraph")]
pub struct BranchGraphDto {
    pub repo: RepoRefDto,
    /// La principal primero.
    pub branches: Vec<GraphBranchDto>,
    /// Los hijos antes que sus padres.
    pub commits: Vec<GraphCommitDto>,
    /// Hay historial que no está aquí: algún padre no viene.
    pub truncated: bool,
    pub more_branches: bool,
}

impl BranchGraphDto {
    #[must_use]
    pub fn new(repo: &Repo, graph: BranchGraph) -> Self {
        Self {
            repo: repo.into(),
            branches: graph
                .branches
                .into_iter()
                .map(|branch| GraphBranchDto::new(repo, branch))
                .collect(),
            commits: graph
                .commits
                .into_iter()
                .map(|commit| GraphCommitDto::new(repo, commit))
                .collect(),
            truncated: graph.truncated,
            more_branches: graph.more_branches,
        }
    }
}
