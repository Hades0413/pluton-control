//! Lo que se pide solo al mirar: los datos de una ejecución, el archivo de su flujo, su historial y el grafo de ramas.
//! Los repositorios se comprueban antes de pedir y otra vez antes de entregar: lo ocultado entretanto no sale.

use pluton_domain::ci::{Job, Run, RunStatus};
use pluton_domain::commit::{CommitDetail, is_commit_sha};
use pluton_domain::detail::CodeLine;
use pluton_domain::graph::{
    BRANCH_COMMITS, BranchGraph, BranchHead, Cached, Commit, build, pull_request_number,
    select_branches,
};
use pluton_domain::id::{RepoId, RunId};
use pluton_domain::insight::{
    Diagnosis, MAX_ANNOTATED_JOBS, RunHistory, RunInfo, RunInsight, WorkflowFile, WorkflowRead,
    called_workflows, job_needs, prune_annotations,
};
use pluton_domain::profile::RepoProfile;
use pluton_domain::repo::Repo;
use secrecy::SecretString;

use crate::ci::RunDetail;
use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository, FetchError, InsightSource, SecretStore};
use crate::scope;

/// «No disponible» en lo que se pide por su nombre es que ya no existe.
fn gone(error: FetchError) -> AppError {
    match error {
        FetchError::Unavailable => AppError::NotFound,
        other => other.into(),
    }
}

/// Lo que comparten los casos de uso: solo atienden a repositorios visibles.
struct Access<'a, S, D, C> {
    secrets: &'a S,
    data: &'a D,
    config: &'a C,
}

impl<S: SecretStore, D: DataRepository, C: ConfigRepository> Access<'_, S, D, C> {
    async fn open(&self, ctx: &Context, repo: RepoId) -> Result<(Repo, SecretString), AppError> {
        let (repo, account) = scope::repo(self.data, self.config, ctx, repo).await?;
        let token = scope::token(self.secrets, ctx, &account).await?;
        Ok((repo, token))
    }

    async fn still_visible(&self, ctx: &Context, repo: RepoId) -> Result<(), AppError> {
        scope::repo(self.data, self.config, ctx, repo).await?;
        Ok(())
    }

    /// La ejecución tiene que estar en caché y ser de este repositorio.
    async fn run(&self, ctx: &Context, repo: RepoId, run: RunId) -> Result<Run, AppError> {
        let runs = self.data.repo_runs(ctx, repo).await?;
        runs.into_iter()
            .find(|cached| cached.id == run)
            .ok_or(AppError::NotFound)
    }
}

macro_rules! use_case {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        pub struct $name<'a, G, S, D, C> {
            pub github: &'a G,
            pub secrets: &'a S,
            pub data: &'a D,
            pub config: &'a C,
        }

        impl<G, S, D, C> $name<'_, G, S, D, C> {
            fn access(&self) -> Access<'_, S, D, C> {
                Access {
                    secrets: self.secrets,
                    data: self.data,
                    config: self.config,
                }
            }
        }
    };
}

use_case!(
    /// Lo que se añade al detalle de una ejecución abierta. Nunca hace fallar el detalle.
    GetRunInsight
);
use_case!(
    /// El archivo de un flujo en el commit de una ejecución.
    GetWorkflowFile
);
use_case!(
    /// Las últimas ejecuciones del flujo de una ejecución en su rama.
    GetRunHistory
);
use_case!(
    /// Las ramas de un repositorio y sus commits recientes.
    GetBranchGraph
);

use_case!(
    /// Un commit con sus archivos y diferencias.
    GetCommit
);
use_case!(
    /// La ficha de un repositorio.
    GetRepoOverview
);

fn broken(status: RunStatus) -> bool {
    matches!(status, RunStatus::Completed(conclusion) if conclusion.is_broken())
}

impl<G, S, D, C> GetRunInsight<'_, G, S, D, C>
where
    G: InsightSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// Vacío si el repositorio ya no se ve, falta el token o los trabajos no se han podido actualizar (no se pide más
    /// a quien ya está fallando).
    pub async fn execute(&self, ctx: &Context, detail: &RunDetail) -> RunInsight {
        let access = self.access();
        let repo = detail.repo.id;
        if detail.refresh_error.is_some() {
            return RunInsight::default();
        }
        let Ok((visible, token)) = access.open(ctx, repo).await else {
            return RunInsight::default();
        };
        let insight = self.read(ctx, &visible, detail, &token).await;
        match access.still_visible(ctx, repo).await {
            Ok(()) => insight,
            Err(_) => RunInsight::default(),
        }
    }

    async fn read(
        &self,
        ctx: &Context,
        repo: &Repo,
        detail: &RunDetail,
        token: &SecretString,
    ) -> RunInsight {
        let mut insight = RunInsight::default();
        self.annotate(repo, &detail.jobs, token, &mut insight).await;
        let Ok(info) = self.github.run_info(repo, detail.run.id, token).await else {
            return insight;
        };
        let stuck = detail.jobs.is_empty() && broken(detail.run.status);
        if let Some(path) = info.workflow_path.as_deref()
            && (stuck || !detail.jobs.is_empty())
            && let Ok(file) = self.github.workflow(repo, path, &info.sha, token).await
        {
            if stuck {
                insight.diagnosis = self.diagnose(repo, path, &info.sha, file.read, token).await;
            } else if let WorkflowRead::Understood(outline) = &file.read {
                insight.needs = job_needs(outline, &detail.jobs);
            }
        }
        insight.info = Some(self.linked(ctx, repo.id, info).await);
        insight
    }

    /// GitHub no dice el PR de una copia: lo puede decir la caché o el mensaje del commit.
    async fn linked(&self, ctx: &Context, repo: RepoId, mut info: RunInfo) -> RunInfo {
        if info.pull_request.is_none() {
            let cached = self.data.pull_requests(ctx).await;
            info.pull_request = cached
                .unwrap_or_default()
                .iter()
                .find(|pull| pull.repo_id == repo && pull.sha == info.sha)
                .map(|pull| pull.number)
                .or_else(|| pull_request_number(info.commit_message.as_deref()?));
        }
        info
    }

    async fn annotate(
        &self,
        repo: &Repo,
        jobs: &[Job],
        token: &SecretString,
        insight: &mut RunInsight,
    ) {
        let mut found = Vec::new();
        for job in jobs
            .iter()
            .filter(|job| broken(job.status))
            .take(MAX_ANNOTATED_JOBS)
        {
            let Ok(annotations) = self.github.annotations(repo, job.id, token).await else {
                insight.annotations_available = false;
                break;
            };
            found.extend(annotations);
        }
        insight.annotations = prune_annotations(found);
    }

    /// Mira el flujo y los locales que llama. Si alguno no se puede leer o analizar, no se afirma nada de él.
    async fn diagnose(
        &self,
        repo: &Repo,
        path: &str,
        commit: &str,
        read: WorkflowRead,
        token: &SecretString,
    ) -> Option<Diagnosis> {
        let invalid = |path: &str, read: &WorkflowRead| match read {
            WorkflowRead::Invalid { line, message } => Some(Diagnosis::InvalidWorkflow {
                path: path.to_owned(),
                line: *line,
                message: message.clone(),
            }),
            _ => None,
        };
        if let Some(found) = invalid(path, &read) {
            return Some(found);
        }
        let WorkflowRead::Understood(outline) = read else {
            return None;
        };
        for called in called_workflows(&outline) {
            let file = self.github.workflow(repo, &called, commit, token).await;
            if let Some(found) = file.ok().and_then(|file| invalid(&called, &file.read)) {
                return Some(found);
            }
        }
        Some(Diagnosis::NeverStarted {
            path: path.to_owned(),
        })
    }
}

impl<G, S, D, C> GetWorkflowFile<'_, G, S, D, C>
where
    G: InsightSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// Sin `path`, el flujo de la ejecución.
    ///
    /// # Errors
    ///
    /// Si el repositorio no es visible, la ejecución no está o no tiene archivo, `path` no es el suyo ni uno de los
    /// locales que llama, no hay token o falla la petición.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
        run: RunId,
        path: Option<&str>,
    ) -> Result<(Repo, WorkflowFile), AppError> {
        let access = self.access();
        let (visible, token) = access.open(ctx, repo).await?;
        access.run(ctx, repo, run).await?;
        let info = self
            .github
            .run_info(&visible, run, &token)
            .await
            .map_err(gone)?;
        let main = info.workflow_path.ok_or(AppError::NotFound)?;
        let source = self
            .github
            .workflow(&visible, &main, &info.sha, &token)
            .await
            .map_err(gone)?;
        let mut paths = vec![main.clone()];
        if let WorkflowRead::Understood(outline) = &source.read {
            paths.extend(called_workflows(outline));
        }
        let wanted = path.unwrap_or(&main);
        if !paths.iter().any(|allowed| allowed == wanted) {
            return Err(AppError::NotFound);
        }
        let source = if wanted == main {
            source
        } else {
            self.github
                .workflow(&visible, wanted, &info.sha, &token)
                .await
                .map_err(gone)?
        };
        let diagnosis_line = match source.read {
            WorkflowRead::Invalid { line, .. } => line,
            _ => None,
        };
        let content = source.content.map(|mut lines: Vec<CodeLine>| {
            for line in &mut lines {
                line.flagged = Some(line.number) == diagnosis_line;
            }
            lines
        });
        access.still_visible(ctx, repo).await?;
        let file = WorkflowFile {
            path: wanted.to_owned(),
            commit: info.sha,
            paths,
            content,
            diagnosis_line,
        };
        Ok((visible, file))
    }
}

impl<G, S, D, C> GetRunHistory<'_, G, S, D, C>
where
    G: InsightSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// # Errors
    ///
    /// Si el repositorio no es visible, la ejecución no está, no hay token o falla la petición.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
        run: RunId,
    ) -> Result<(Repo, RunHistory), AppError> {
        let access = self.access();
        let (visible, token) = access.open(ctx, repo).await?;
        access.run(ctx, repo, run).await?;
        let info = self
            .github
            .run_info(&visible, run, &token)
            .await
            .map_err(gone)?;
        let runs = self
            .github
            .flow_runs(&visible, info.workflow_id, &info.branch, &token)
            .await
            .map_err(gone)?;
        access.still_visible(ctx, repo).await?;
        Ok((visible, RunHistory::new(runs)))
    }
}

impl<G, S, D, C> GetBranchGraph<'_, G, S, D, C>
where
    G: InsightSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// Como mucho una petición de ramas, una de etiquetas y una de commits por rama elegida.
    ///
    /// # Errors
    ///
    /// Si el repositorio no es visible, no hay token o falla alguna petición.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
    ) -> Result<(Repo, BranchGraph), AppError> {
        let access = self.access();
        let (visible, token) = access.open(ctx, repo).await?;
        let runs = self.data.repo_runs(ctx, repo).await?;
        let pull_requests = self.data.pull_requests(ctx).await?;
        let cached = Cached {
            repo,
            runs: &runs,
            pull_requests: &pull_requests,
        };
        // Las etiquetas son un añadido: sin ellas el grafo sale igual.
        let (graph, tags) = tokio::join!(
            self.graph(&visible, cached, &token),
            self.github.tags(&visible, &token),
        );
        let mut graph = graph?;
        graph.tag(&tags.unwrap_or_default());
        access.still_visible(ctx, repo).await?;
        Ok((visible, graph))
    }

    async fn graph(
        &self,
        visible: &Repo,
        cached: Cached<'_>,
        token: &SecretString,
    ) -> Result<BranchGraph, AppError> {
        let list = self.github.branches(visible, token).await.map_err(gone)?;
        let default = visible.default_branch.clone();
        let mut heads: Vec<BranchHead> = select_branches(&list.branches, &default, cached)
            .into_iter()
            .cloned()
            .collect();
        // La principal puede no estar en la primera página de ramas.
        if !list.branches.is_empty() && !heads.iter().any(|head| head.name == default) {
            heads.insert(
                0,
                BranchHead {
                    name: default.clone(),
                    sha: String::new(),
                    protected: None,
                },
            );
        }
        let (heads, lists) = self.history(visible, heads, token).await?;
        let left_out = |branch: &BranchHead| heads.iter().all(|head| head.name != branch.name);
        let more = list.more || list.branches.iter().any(left_out);
        Ok(build(&heads, &default, lists, cached, more))
    }

    /// Los commits de cada rama. La que ya no existe (o un repositorio vacío) se queda fuera.
    async fn history(
        &self,
        repo: &Repo,
        heads: Vec<BranchHead>,
        token: &SecretString,
    ) -> Result<(Vec<BranchHead>, Vec<Vec<Commit>>), AppError> {
        let mut kept = Vec::new();
        let mut lists = Vec::new();
        for mut head in heads {
            let from = if head.sha.is_empty() {
                &head.name
            } else {
                &head.sha
            };
            let mut commits = match self.github.commits(repo, from, token).await {
                Ok(commits) => commits,
                Err(FetchError::Unavailable) => continue,
                Err(error) => return Err(error.into()),
            };
            commits.truncate(BRANCH_COMMITS);
            if head.sha.is_empty() {
                let Some(first) = commits.first() else {
                    continue;
                };
                head.sha.clone_from(&first.sha);
            }
            kept.push(head);
            lists.push(commits);
        }
        Ok((kept, lists))
    }
}

impl<G, S, D, C> GetCommit<'_, G, S, D, C>
where
    G: InsightSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// # Errors
    ///
    /// Si el repositorio no es visible, `sha` no es un identificador de commit o ya no existe, no hay token o falla la
    /// petición.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
        sha: &str,
    ) -> Result<(Repo, CommitDetail), AppError> {
        if !is_commit_sha(sha) {
            return Err(AppError::NotFound);
        }
        let access = self.access();
        let (visible, token) = access.open(ctx, repo).await?;
        let detail = self
            .github
            .commit_detail(&visible, sha, &token)
            .await
            .map_err(gone)?;
        access.still_visible(ctx, repo).await?;
        Ok((visible, detail))
    }
}

impl<G, S, D, C> GetRepoOverview<'_, G, S, D, C>
where
    G: InsightSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// # Errors
    ///
    /// Si el repositorio no es visible o ya no existe, no hay token o no se puede leer el repositorio.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
    ) -> Result<(Repo, RepoProfile), AppError> {
        let access = self.access();
        let (visible, token) = access.open(ctx, repo).await?;
        let profile = self
            .github
            .repo_profile(&visible, &token)
            .await
            .map_err(gone)?;
        access.still_visible(ctx, repo).await?;
        Ok((visible, profile))
    }
}
