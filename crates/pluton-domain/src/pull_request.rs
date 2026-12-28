//! Pull requests y la definición de «en verde».

use crate::ci::{Conclusion, Run, RunStatus};
use crate::id::{PullRequestId, RepoId};
use crate::link::GitHubUrl;
use crate::time::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub id: PullRequestId,
    pub repo_id: RepoId,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub draft: bool,
    pub branch: String,
    /// Último commit de la rama.
    pub sha: String,
    pub url: GitHubUrl,
    /// Cuándo se abrió; `None` en lo guardado por una versión anterior.
    pub created_at: Option<Timestamp>,
}

/// Cómo van las ejecuciones de Actions de un commit, según lo que hay en caché.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitCi {
    Passing,
    Failing,
    Running,
    /// Terminaron sin fallar, pero no todas correctas (canceladas, omitidas…).
    Inconclusive,
    NoRuns,
}

/// Un fallo manda sobre lo que siga en marcha.
#[must_use]
pub fn commit_ci<'a>(repo: RepoId, sha: &str, runs: impl IntoIterator<Item = &'a Run>) -> CommitCi {
    let mut result = CommitCi::NoRuns;
    for run in runs
        .into_iter()
        .filter(|run| run.repo_id == repo && run.sha == sha)
    {
        let this = match run.status {
            RunStatus::Completed(conclusion) if conclusion.is_broken() => return CommitCi::Failing,
            RunStatus::Completed(Conclusion::Success) => CommitCi::Passing,
            RunStatus::Completed(_) => CommitCi::Inconclusive,
            _ => CommitCi::Running,
        };
        result = match (result, this) {
            (CommitCi::NoRuns | CommitCi::Passing, _)
            | (CommitCi::Inconclusive, CommitCi::Running) => this,
            _ => result,
        };
    }
    result
}

impl PullRequest {
    /// No es borrador, tiene ejecuciones del último commit y todas terminaron bien.
    #[must_use]
    pub fn is_green<'a>(&self, runs: impl IntoIterator<Item = &'a Run>) -> bool {
        if self.draft {
            return false;
        }
        let mut any = false;
        let all = runs
            .into_iter()
            .filter(|run| run.repo_id == self.repo_id && run.sha == self.sha)
            .all(|run| {
                any = true;
                run.status == RunStatus::Completed(Conclusion::Success)
            });
        any && all
    }
}
