//! Pull requests y la definición de «en verde».

use crate::ci::{Conclusion, Run, RunStatus};
use crate::id::{PullRequestId, RepoId};
use crate::link::GitHubUrl;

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
