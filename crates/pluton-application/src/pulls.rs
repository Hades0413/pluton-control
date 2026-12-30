//! Los PR abiertos de todos los repositorios visibles, solo con la caché.

use std::cmp::Reverse;
use std::collections::HashMap;

use pluton_domain::ci::Run;
use pluton_domain::id::RepoId;
use pluton_domain::pull_request::{CommitCi, PullRequest, commit_ci};
use pluton_domain::repo::Repo;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository};
use crate::scope;

/// Los mismos repositorios que en «Hoy»: ni excluidos ni de un propietario oculto.
pub struct ListPullRequests<'a, D, C> {
    pub data: &'a D,
    pub config: &'a C,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenPull {
    pub repo: Repo,
    pub pull: PullRequest,
    pub ci: CommitCi,
}

impl<D: DataRepository, C: ConfigRepository> ListPullRequests<'_, D, C> {
    /// El más reciente primero; los que no tienen fecha, al final.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context) -> Result<Vec<OpenPull>, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let repos: HashMap<RepoId, Repo> = scope::repos(self.data, ctx, &accounts, &rules)
            .await?
            .into_iter()
            .map(|repo| (repo.id, repo))
            .collect();
        let mut runs: HashMap<RepoId, Vec<Run>> = HashMap::new();
        for run in self.data.deciding_runs(ctx).await? {
            runs.entry(run.repo_id).or_default().push(run);
        }
        let mut found: Vec<OpenPull> = self
            .data
            .pull_requests(ctx)
            .await?
            .into_iter()
            .filter_map(|pull| {
                let repo = repos.get(&pull.repo_id)?.clone();
                let of_repo = runs.get(&repo.id).into_iter().flatten();
                let ci = commit_ci(repo.id, &pull.sha, of_repo);
                Some(OpenPull { repo, pull, ci })
            })
            .collect();
        found.sort_by(|a, b| {
            let key = |open: &OpenPull| Reverse(open.pull.created_at);
            key(a).cmp(&key(b)).then_with(|| {
                let name = |open: &OpenPull| {
                    (
                        open.repo.owner.clone(),
                        open.repo.name.clone(),
                        open.pull.number,
                    )
                };
                name(a).cmp(&name(b))
            })
        });
        Ok(found)
    }
}
