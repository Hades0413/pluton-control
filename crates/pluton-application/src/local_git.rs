//! «Git local»: la lista de repositorios, qué puede pedir la ventana y una sola acción a la vez en cada uno. La ventana
//! solo conoce ids; las rutas salen de la lista guardada o de la última búsqueda.

#![expect(
    clippy::missing_errors_doc,
    reason = "todo falla con `LocalGitError`, descrito en sus variantes"
)]

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use pluton_domain::commit::is_commit_sha;
use pluton_domain::git::lockfiles::Declared;
use pluton_domain::git::names::{is_ref_name, is_repo_path};
use pluton_domain::git::review::{DependencyReport, Review, ReviewScope};
use pluton_domain::git::versions::vulnerabilities;
use pluton_domain::git::{
    Area, Blame, CloneOutcome, Compare, ConflictFile, FileDiff, FoundRepo, FoundRepos, GitAction,
    GitFailure, GitProblem, History, LocalCommitDetail, LocalRepo, LocalRepos, LostCommits,
    MAX_HISTORY, MergePreview, Outcome, RebasePlan, State, StoredRepo, folder_name, shown_folder,
};
use pluton_domain::id::RepoId;

use crate::context::Context;
use crate::error::AppError;
use crate::git_journal::Journal;
use crate::ports::{
    Advisories, AdvisorySource, ConfigRepository, DataRepository, GitWorkspace, LocalRepoStore,
};
use crate::scope;

/// Repositorios que se miran a la vez al listar.
const PARALLEL: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LocalGitError {
    /// El id no es de la lista ni de la última búsqueda.
    #[error("unknown repository")]
    NotFound,
    #[error("the list of repositories could not be read or saved")]
    Store,
    #[error("git failed: {0:?}")]
    Git(GitProblem),
}

impl From<GitFailure> for LocalGitError {
    fn from(failure: GitFailure) -> Self {
        Self::Git(failure.problem)
    }
}

/// Las vulnerabilidades publicadas de unas dependencias. Solo a petición: envía sus nombres y versiones.
pub struct CheckDependencies<'a, A> {
    pub source: &'a A,
}

impl<A: AdvisorySource> CheckDependencies<'_, A> {
    pub async fn execute(&self, declared: Declared) -> Result<DependencyReport, AppError> {
        let asked: Vec<_> = declared.packages.keys().cloned().collect();
        // Sin paquetes públicos no se sale a la red.
        let found = if asked.is_empty() {
            Advisories {
                complete: true,
                ..Advisories::default()
            }
        } else {
            self.source.advisories(&asked).await?
        };
        let (vulnerabilities, understood) = vulnerabilities(&declared.packages, &found.list);
        Ok(DependencyReport {
            packages: found.asked,
            skipped: declared.skipped,
            vulnerabilities,
            complete: declared.complete && found.complete && understood,
        })
    }
}

/// El propietario y el nombre de un repositorio de GitHub que ya se ve, para clonarlo.
pub struct CloneSource<'a, D, C> {
    pub data: &'a D,
    pub config: &'a C,
}

impl<D: DataRepository, C: ConfigRepository> CloneSource<'_, D, C> {
    pub async fn execute(&self, ctx: &Context, id: RepoId) -> Result<(String, String), AppError> {
        let (repo, _) = scope::repo(self.data, self.config, ctx, id).await?;
        Ok((repo.owner, repo.name))
    }
}

#[derive(Default)]
struct Memory {
    searches: u64,
    /// Lo hallado en la última búsqueda, por id.
    found: HashMap<String, PathBuf>,
}

/// Los cerrojos son cortos y protegen datos sustituibles: envenenados, se siguen usando.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct LocalGit<W, S> {
    workspace: W,
    store: S,
    home: Option<PathBuf>,
    memory: Mutex<Memory>,
    /// Lo que se puede deshacer en cada repositorio; solo mientras la aplicación está abierta.
    journal: Mutex<Journal>,
    /// Las acciones en marcha y cómo cortarlas.
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

/// Mientras vive, nadie más actúa sobre ese repositorio.
struct Turn<'a> {
    running: &'a Mutex<HashMap<String, Arc<AtomicBool>>>,
    key: String,
    cancel: Arc<AtomicBool>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        lock(self.running).remove(&self.key);
    }
}

impl<W: GitWorkspace, S: LocalRepoStore> LocalGit<W, S> {
    pub fn new(workspace: W, store: S, home: Option<PathBuf>) -> Self {
        Self {
            workspace,
            store,
            home,
            memory: Mutex::default(),
            journal: Mutex::default(),
            running: Mutex::default(),
        }
    }

    fn stored(&self) -> Result<Vec<StoredRepo>, LocalGitError> {
        self.store.local_repos().map_err(|_| LocalGitError::Store)
    }

    fn repo(&self, id: &str) -> Result<StoredRepo, LocalGitError> {
        self.stored()?
            .into_iter()
            .find(|repo| repo.id == id)
            .ok_or(LocalGitError::NotFound)
    }

    /// La carpeta de un repositorio de la lista, para abrirla.
    pub fn folder(&self, id: &str) -> Result<PathBuf, LocalGitError> {
        Ok(self.repo(id)?.path)
    }

    fn summarise(&self, repo: &StoredRepo) -> LocalRepo {
        LocalRepo {
            id: repo.id.clone(),
            name: folder_name(&repo.path),
            folder: shown_folder(&repo.path, self.home.as_deref()),
            summary: self.workspace.summary(&repo.path),
        }
    }

    /// Todos los de la lista, de cuatro en cuatro como mucho.
    pub fn list(&self) -> Result<LocalRepos, LocalGitError> {
        let stored = self.stored()?;
        let git_version = self.workspace.version();
        if git_version.is_none() {
            return Ok(LocalRepos {
                git_version,
                repos: Vec::new(),
            });
        }
        let next = AtomicUsize::new(0);
        let done = Mutex::new(Vec::with_capacity(stored.len()));
        thread::scope(|scope| {
            for _ in 0..PARALLEL.min(stored.len()) {
                scope.spawn(|| {
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(repo) = stored.get(at) else { break };
                        let summary = self.summarise(repo);
                        lock(&done).push((at, summary));
                    }
                });
            }
        });
        let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
        done.sort_by_key(|(at, _)| *at);
        Ok(LocalRepos {
            git_version,
            repos: done.into_iter().map(|(_, repo)| repo).collect(),
        })
    }

    /// Busca en la carpeta elegida; `None` si no se eligió ninguna.
    pub fn find(&self, folder: Option<&Path>) -> Result<FoundRepos, LocalGitError> {
        let Some(folder) = folder else {
            return Ok(FoundRepos {
                folder: None,
                repos: Vec::new(),
                truncated: false,
            });
        };
        let added: HashSet<PathBuf> = self.stored()?.into_iter().map(|repo| repo.path).collect();
        let found = self.workspace.find(folder);
        let mut memory = lock(&self.memory);
        memory.searches += 1;
        let search = memory.searches;
        memory.found.clear();
        let repos = found
            .paths
            .into_iter()
            .enumerate()
            .map(|(number, path)| {
                let id = format!("f{search}-{number}");
                let repo = FoundRepo {
                    id: id.clone(),
                    name: folder_name(&path),
                    folder: shown_folder(&path, self.home.as_deref()),
                    added: added.contains(&path),
                };
                memory.found.insert(id, path);
                repo
            })
            .collect();
        drop(memory);
        Ok(FoundRepos {
            folder: Some(shown_folder(folder, self.home.as_deref())),
            repos,
            truncated: found.truncated,
        })
    }

    /// Solo lo de la última búsqueda; con un id que no lo sea no se añade nada.
    pub fn add(&self, ids: &[String]) -> Result<LocalRepos, LocalGitError> {
        let paths = {
            let memory = lock(&self.memory);
            ids.iter()
                .map(|id| memory.found.get(id).cloned().ok_or(LocalGitError::NotFound))
                .collect::<Result<Vec<_>, _>>()?
        };
        self.store
            .add_local_repos(&paths)
            .map_err(|_| LocalGitError::Store)?;
        self.list()
    }

    /// Solo de la lista: en el disco no se toca nada.
    pub fn remove(&self, id: &str) -> Result<LocalRepos, LocalGitError> {
        self.store
            .remove_local_repo(id)
            .map_err(|_| LocalGitError::Store)?;
        self.list()
    }

    fn read_state(&self, repo: &StoredRepo) -> Result<State, GitFailure> {
        let state = self.workspace.state(&repo.path)?;
        Ok(State {
            id: repo.id.clone(),
            name: folder_name(&repo.path),
            folder: shown_folder(&repo.path, self.home.as_deref()),
            repo: state,
            undo: None,
            redo: None,
        })
    }

    /// Con lo que ahora mismo se puede deshacer y rehacer.
    fn offered(&self, mut state: State) -> Box<State> {
        let (undo, redo) = lock(&self.journal).offer(&state.id, &state.repo);
        state.undo = undo;
        state.redo = redo;
        Box::new(state)
    }

    pub fn state(&self, id: &str) -> Result<Outcome, LocalGitError> {
        let repo = self.repo(id)?;
        Ok(match self.read_state(&repo) {
            Ok(state) => Outcome::Done(self.offered(state)),
            Err(failure) => Outcome::Failed {
                problem: failure.problem,
                output: failure.output,
                state: None,
            },
        })
    }

    pub fn history(
        &self,
        id: &str,
        limit: u32,
        path: Option<&str>,
    ) -> Result<History, LocalGitError> {
        let repo = self.repo(id)?;
        if path.is_some_and(|path| !is_repo_path(path)) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        let limit = limit.clamp(1, MAX_HISTORY);
        Ok(self.workspace.history(&repo.path, limit, path)?)
    }

    pub fn commit(&self, id: &str, sha: &str) -> Result<LocalCommitDetail, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_commit_sha(sha) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.commit(&repo.path, sha)?)
    }

    pub fn diff(&self, id: &str, area: Area, path: &str) -> Result<FileDiff, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_repo_path(path) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.diff(&repo.path, area, path)?)
    }

    pub fn blame(&self, id: &str, path: &str) -> Result<Blame, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_repo_path(path) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.blame(&repo.path, path)?)
    }

    fn turn(&self, key: &str) -> Option<Turn<'_>> {
        let cancel = Arc::new(AtomicBool::new(false));
        match lock(&self.running).entry(key.to_owned()) {
            Entry::Occupied(_) => return None,
            Entry::Vacant(free) => free.insert(Arc::clone(&cancel)),
        };
        Some(Turn {
            running: &self.running,
            key: key.to_owned(),
            cancel,
        })
    }

    /// Valida, toma el turno (si está ocupado, `Locked`), actúa y vuelve a mirar.
    pub fn act(&self, id: &str, action: &GitAction) -> Result<Outcome, LocalGitError> {
        let repo = self.repo(id)?;
        let failed = |failure: GitFailure, state: Option<State>| Outcome::Failed {
            problem: failure.problem,
            output: failure.output,
            state: state.map(|state| self.offered(state)),
        };
        if !action.is_valid()
            || matches!(action, GitAction::TrackBranch { remote_branch } if !tracked_name(remote_branch))
        {
            return Ok(failed(
                GitProblem::Invalid.into(),
                self.read_state(&repo).ok(),
            ));
        }
        let Some(turn) = self.turn(id) else {
            return Ok(failed(GitProblem::Locked.into(), None));
        };
        // Cómo estaba antes, solo si hace falta para poder deshacerlo.
        let before = lock(&self.journal)
            .watches(id, action)
            .then(|| self.read_state(&repo))
            .and_then(Result::ok);
        let done = match action {
            GitAction::Undo { token } => self.rewind(&repo, token, false, before.as_ref(), &turn),
            GitAction::Redo { token } => self.rewind(&repo, token, true, before.as_ref(), &turn),
            _ => self.workspace.act(&repo.path, action, &turn.cancel),
        };
        let state = self.read_state(&repo);
        if let (Some(before), Ok(after)) = (&before, &state) {
            lock(&self.journal).record(id, action, &before.repo, &after.repo, done.is_ok());
        }
        Ok(match (done, state) {
            (Ok(()), Ok(state)) => Outcome::Done(self.offered(state)),
            (Ok(()), Err(failure)) => failed(failure, None),
            (Err(failure), state) => failed(failure, state.ok()),
        })
    }

    fn rewind(
        &self,
        repo: &StoredRepo,
        token: &str,
        forward: bool,
        now: Option<&State>,
        turn: &Turn<'_>,
    ) -> Result<(), GitFailure> {
        let now = now.ok_or(GitProblem::Changed)?;
        let plan = lock(&self.journal)
            .plan(&repo.id, token, forward, &now.repo)
            .ok_or(GitProblem::Changed)?;
        self.workspace.rewind(&repo.path, &plan, &turn.cancel)?;
        lock(&self.journal).moved(&repo.id, forward);
        Ok(())
    }

    pub fn rebase_plan(&self, id: &str, base: &str) -> Result<RebasePlan, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_commit_sha(base) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.rebase_plan(&repo.path, base)?)
    }

    pub fn conflict(&self, id: &str, path: &str) -> Result<ConflictFile, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_repo_path(path) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.conflict(&repo.path, path)?)
    }

    pub fn preview_merge(&self, id: &str, branch: &str) -> Result<MergePreview, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_ref_name(branch) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.preview_merge(&repo.path, branch)?)
    }

    pub fn compare(
        &self,
        id: &str,
        from: &str,
        to: Option<&str>,
    ) -> Result<Compare, LocalGitError> {
        let repo = self.repo(id)?;
        if !is_commit_sha(from) || to.is_some_and(|to| !is_commit_sha(to)) {
            return Err(LocalGitError::Git(GitProblem::Invalid));
        }
        Ok(self.workspace.compare(&repo.path, from, to)?)
    }

    /// Sin turno: solo mira.
    pub fn review(&self, id: &str, scope: ReviewScope) -> Result<Review, LocalGitError> {
        let repo = self.repo(id)?;
        Ok(self.workspace.review(&repo.path, scope)?)
    }

    /// Lo que declaran sus archivos de versiones, para preguntar por ello aparte.
    pub fn packages(&self, id: &str) -> Result<Declared, LocalGitError> {
        let repo = self.repo(id)?;
        Ok(self.workspace.packages(&repo.path)?)
    }

    pub fn lost_commits(&self, id: &str) -> Result<LostCommits, LocalGitError> {
        let repo = self.repo(id)?;
        Ok(self.workspace.lost_commits(&repo.path)?)
    }

    /// `parent` en `None`: se cerró el selector.
    pub fn add_worktree(
        &self,
        id: &str,
        branch: &str,
        parent: Option<&Path>,
    ) -> Result<Outcome, LocalGitError> {
        let repo = self.repo(id)?;
        let outcome = |done: Result<(), GitFailure>| {
            let state = self.read_state(&repo).ok().map(|state| self.offered(state));
            match (done, state) {
                (Ok(()), Some(state)) => Outcome::Done(state),
                (Ok(()), None) => Outcome::Failed {
                    problem: GitProblem::Failed,
                    output: None,
                    state: None,
                },
                (Err(failure), state) => Outcome::Failed {
                    problem: failure.problem,
                    output: failure.output,
                    state,
                },
            }
        };
        if !is_ref_name(branch) {
            return Ok(outcome(Err(GitProblem::Invalid.into())));
        }
        let Some(parent) = parent else {
            return Ok(outcome(Err(GitProblem::Cancelled.into())));
        };
        let Some(turn) = self.turn(id) else {
            return Ok(outcome(Err(GitProblem::Locked.into())));
        };
        Ok(outcome(self.workspace.add_worktree(
            &repo.path,
            branch,
            parent,
            &turn.cancel,
        )))
    }

    /// La añade a la lista (si no estaba) para trabajar en ella.
    pub fn open_worktree(&self, id: &str, worktree: &str) -> Result<LocalRepo, LocalGitError> {
        let repo = self.repo(id)?;
        let folder = self.workspace.worktree_folder(&repo.path, worktree)?;
        self.store
            .add_local_repos(std::slice::from_ref(&folder))
            .map_err(|_| LocalGitError::Store)?;
        self.stored()?
            .into_iter()
            .find(|repo| repo.path == folder)
            .map(|repo| self.summarise(&repo))
            .ok_or(LocalGitError::Store)
    }

    pub fn cancel(&self, key: &str) {
        if let Some(cancel) = lock(&self.running).get(key) {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Clona `owner/name` dentro de `parent` (`None` si se cerró el selector) y lo añade. Se corta con
    /// [`Self::cancel`] y el id del repositorio de GitHub.
    pub fn clone_repo(
        &self,
        key: &str,
        owner: &str,
        name: &str,
        ssh: bool,
        parent: Option<&Path>,
    ) -> CloneOutcome {
        let failed = |failure: GitFailure| CloneOutcome::Failed {
            problem: failure.problem,
            output: failure.output,
        };
        let Some(parent) = parent else {
            return CloneOutcome::NoFolder;
        };
        // Los nombres vienen de GitHub, pero acaban en una ruta y en una dirección.
        let part = |text: &str| is_ref_name(text) && !text.contains('/');
        let dotted = name.starts_with('.') && !matches!(name, "." | "..") && !name.contains('/');
        if !part(owner) || !(part(name) || dotted && is_ref_name(name.trim_start_matches('.'))) {
            return failed(GitProblem::Invalid.into());
        }
        let Some(turn) = self.turn(key) else {
            return failed(GitProblem::Locked.into());
        };
        let url = if ssh {
            format!("git@github.com:{owner}/{name}.git")
        } else {
            format!("https://github.com/{owner}/{name}.git")
        };
        let target = parent.join(name);
        if let Err(failure) = self.workspace.clone_into(&url, &target, &turn.cancel) {
            return failed(failure);
        }
        if self
            .store
            .add_local_repos(std::slice::from_ref(&target))
            .is_err()
        {
            return failed(GitProblem::Failed.into());
        }
        match self
            .stored()
            .ok()
            .and_then(|repos| repos.into_iter().find(|repo| repo.path == target))
        {
            Some(repo) => CloneOutcome::Done(self.summarise(&repo)),
            None => failed(GitProblem::Failed.into()),
        }
    }
}

/// `remoto/rama`, y la rama vale como nombre local.
fn tracked_name(remote_branch: &str) -> bool {
    remote_branch
        .split_once('/')
        .is_some_and(|(_, branch)| is_ref_name(branch))
}

#[cfg(test)]
#[path = "local_git_tests.rs"]
mod tests;
