//! El `git` del sistema, con la configuración, las claves, la firma y los *hooks* de la persona.
//!
//! Dos reglas mandan: **mirar no ejecuta nada del repositorio** (ni `fsmonitor`, ni filtros, `textconv`, diff externo,
//! *hooks* ni conexiones) y **ninguna acción pierde cambios sin dejar copia o sin que git se niegue**. Nunca se usa
//! `--no-verify`, `--no-gpg-sign`, `push --force`, `reset --hard`, `clean`, `gc` ni `config` de escritura.

mod act;
mod comments;
mod compare;
mod conflict;
mod copies;
mod cut;
mod extra;
mod find;
mod guard;
mod lines;
mod ops;
mod patches;
mod read;
mod rebase;
mod remote;
mod review;
mod run;
#[cfg(test)]
mod tests;
mod worktree;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use pluton_application::ports::GitWorkspace;
use pluton_domain::git::extra::{CommitHelp, ImagePair, ImageSource, PullPreview};
use pluton_domain::git::lockfiles::Declared;
use pluton_domain::git::problem::classify;
use pluton_domain::git::review::{Review, ReviewScope};
use pluton_domain::git::{
    Area, Blame, CodeSearch, Compare, ConflictFile, FileDiff, Found, GitAction, GitFailure,
    GitProblem, GitResult, History, LocalCommitDetail, LostCommits, MergePreview, Operation,
    RebasePlan, RepoState, RepoSummary, Rewind,
};
use pluton_domain::mask;

use run::{Mode, Output, Run};

/// Lo que se espera al remoto, a un *hook* o a la firma.
const WRITE_TIMEOUT: Duration = Duration::from_mins(5);
const READ_TIMEOUT: Duration = Duration::from_mins(1);
/// De la salida de una orden.
const MAX_OUTPUT: usize = 8 * 1024 * 1024;
/// De lo que se le enseña a la persona.
const MAX_REPORT: usize = 4000;

/// Siempre, mire o cambie.
const ALWAYS: [&str; 10] = [
    // Sin adivinar carpetas renombradas: llevaría archivos a rutas que no se han comprobado.
    "-c",
    "merge.directoryRenames=false",
    // Ni cambiar, ni descartar, ni recolocar entran en los submódulos.
    "-c",
    "submodule.recurse=false",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.quotePath=false",
    "-c",
    "color.ui=false",
];
/// Para que las diferencias salgan siempre igual, sea cual sea la configuración.
const DIFFS: [&str; 12] = [
    "-c",
    "diff.noprefix=false",
    "-c",
    "diff.mnemonicPrefix=false",
    "-c",
    "diff.srcPrefix=a/",
    "-c",
    "diff.dstPrefix=b/",
    "-c",
    "diff.suppressBlankEmpty=false",
    // Si el archivo del orden no está, git no enseña ni un commit.
    "-c",
    "diff.orderFile=/dev/null",
];
/// Mirando, tampoco *hooks* ni `gpg`.
const READING: [&str; 4] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "log.showSignature=false",
];
/// Cambiando, sin limpiezas automáticas por detrás.
const WRITING: [&str; 4] = ["-c", "gc.auto=0", "-c", "maintenance.auto=false"];

/// Procesos que miran a la vez, entre todos los repositorios y ventanas.
const READERS: usize = 4;

#[derive(Default)]
struct Gate {
    busy: Mutex<usize>,
    freed: Condvar,
}

/// Un hueco para mirar; se suelta solo.
struct Slot<'a>(&'a Gate);

impl Gate {
    fn enter(&self) -> Slot<'_> {
        let busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let mut busy = self
            .freed
            .wait_while(busy, |busy| *busy >= READERS)
            .unwrap_or_else(PoisonError::into_inner);
        *busy += 1;
        drop(busy);
        Slot(self)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.freed.notify_one();
    }
}

/// Si la configuración del propio repositorio puede apuntar su carpeta de trabajo a otro sitio.
fn moves_work_tree(repo: &Path) -> bool {
    let Some(dir) = GitCli::git_dir(repo) else {
        return false;
    };
    ["config", "config.worktree"].iter().any(|name| {
        guard::read_small(&dir.join(name), guard::MAX_READ).is_some_and(|bytes| {
            let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
            text.contains("worktree") || text.contains("[include")
        })
    })
}

/// Lo que dice la configuración de un repositorio, leída de una vez.
#[derive(Default)]
struct RepoConfig {
    values: BTreeMap<String, String>,
    /// Para que mirar no ejecute los filtros que declara el propio repositorio.
    neutral: Vec<(String, String)>,
    /// Todos los `remote.*.fetch`, que pueden ser varios.
    refspecs: Vec<(String, String)>,
}

impl RepoConfig {
    fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    fn remotes(&self) -> Vec<String> {
        self.values
            .keys()
            .filter_map(|key| key.strip_prefix("remote.")?.strip_suffix(".url"))
            .map(str::to_owned)
            .collect()
    }

    /// El de la rama, `origin` o el único que haya.
    fn remote_of(&self, branch: Option<&str>) -> Option<String> {
        let remotes = self.remotes();
        branch
            .and_then(|branch| self.get(&format!("branch.{branch}.remote")))
            .map(str::to_owned)
            .or_else(|| remotes.iter().find(|name| *name == "origin").cloned())
            .or_else(|| (remotes.len() == 1).then(|| remotes[0].clone()))
    }

    fn is_true(&self, key: &str) -> bool {
        self.get(key).is_some_and(|value| {
            matches!(
                value.to_ascii_lowercase().as_str(),
                "true" | "yes" | "on" | "1"
            )
        })
    }
}

/// Lo que se le pide a git en un repositorio.
struct Call<'a> {
    repo: &'a Path,
    args: Vec<OsString>,
    config: &'a [(String, String)],
    stdin: Option<Vec<u8>>,
    cancel: Option<&'a AtomicBool>,
    max_output: usize,
    patient: bool,
    /// Menos plazo que el de siempre, al mirar.
    within: Duration,
    env: Vec<(&'static str, OsString)>,
}

impl<'a> Call<'a> {
    fn new<I>(repo: &'a Path, args: I) -> Self
    where
        I: IntoIterator,
        I::Item: AsRef<OsStr>,
    {
        Self {
            repo,
            args: args
                .into_iter()
                .map(|arg| arg.as_ref().to_owned())
                .collect(),
            config: &[],
            stdin: None,
            cancel: None,
            max_output: MAX_OUTPUT,
            patient: false,
            within: READ_TIMEOUT,
            env: Vec::new(),
        }
    }

    /// Las rutas van detrás de `--` y se toman al pie de la letra.
    fn paths<'p>(mut self, paths: impl IntoIterator<Item = &'p str>) -> Self {
        self.args.insert(0, "--literal-pathspecs".into());
        self.args.push("--".into());
        self.args.extend(paths.into_iter().map(OsString::from));
        self
    }

    fn input(mut self, bytes: Vec<u8>) -> Self {
        self.stdin = Some(bytes);
        self
    }

    fn with(mut self, config: &'a [(String, String)]) -> Self {
        self.config = config;
        self
    }

    fn cancel(mut self, cancel: &'a AtomicBool) -> Self {
        self.cancel = Some(cancel);
        self
    }

    fn env(mut self, name: &'static str, value: impl Into<OsString>) -> Self {
        self.env.push((name, value.into()));
        self
    }

    /// Con mucho más plazo: lo que no se puede dejar a medias.
    fn patient(mut self) -> Self {
        self.patient = true;
        self
    }

    fn within(mut self, limit: Duration) -> Self {
        self.within = limit;
        self
    }

    fn cap(mut self, max: usize) -> Self {
        self.max_output = max;
        self
    }
}

/// El `git` del equipo. Lo heredado del proceso se pasa al crearlo.
pub struct GitCli {
    env: Vec<(OsString, OsString)>,
    home: Option<PathBuf>,
    timeout: Duration,
    reading: Gate,
    tips: Mutex<BTreeMap<PathBuf, read::Tip>>,
    refs: Mutex<BTreeMap<PathBuf, read::Listed>>,
    /// No cambia mientras la aplicación está abierta; si aún no está instalado, se vuelve a preguntar.
    version: OnceLock<String>,
    /// La búsqueda en el código en marcha: otra nueva la corta.
    searching: Mutex<Arc<AtomicBool>>,
}

impl GitCli {
    #[must_use]
    pub fn new(env: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        let env: Vec<_> = env.into_iter().collect();
        let home = env
            .iter()
            .find(|(name, _)| name == "HOME")
            .map(|(_, value)| PathBuf::from(value))
            .filter(|home| home.is_absolute() && home.parent().is_some());
        Self {
            env,
            home,
            timeout: WRITE_TIMEOUT,
            reading: Gate::default(),
            tips: Mutex::default(),
            refs: Mutex::default(),
            version: OnceLock::new(),
            searching: Mutex::default(),
        }
    }

    fn call(&self, mode: Mode, mut call: Call<'_>) -> GitResult<Output> {
        let settings: &[&str] = match mode {
            Mode::Read => &READING,
            Mode::Write => &WRITING,
        };
        let args = ALWAYS
            .iter()
            .chain(&DIFFS)
            .chain(settings)
            .map(OsString::from)
            .chain(call.args.drain(..))
            .collect();
        let _slot = (mode == Mode::Read).then(|| self.reading.enter());
        let work_tree = moves_work_tree(call.repo).then_some(call.repo);
        run::run(
            Run {
                program: "git",
                dir: call.repo,
                args,
                config: call.config,
                stdin: call.stdin,
                mode,
                max_output: call.max_output,
                timeout: match mode {
                    Mode::Read => call.within.min(self.timeout),
                    Mode::Write if call.patient => self.timeout * 6,
                    Mode::Write => self.timeout,
                },
                cancel: call.cancel,
                ceiling: call.repo.parent(),
                work_tree,
                env: call.env,
            },
            &self.env,
        )
    }

    /// Mirar, salga como salga.
    fn look(&self, call: Call<'_>) -> GitResult<Output> {
        self.call(Mode::Read, call)
    }

    /// Mirar y que tenga que salir bien.
    fn read(&self, call: Call<'_>) -> GitResult<Output> {
        let output = self.look(call)?;
        if output.ok() {
            Ok(output)
        } else {
            Err(self.failure(&output))
        }
    }

    /// Cambiar algo.
    fn write(&self, call: Call<'_>) -> GitResult<Output> {
        let output = self.call(Mode::Write, call)?;
        // Lo mató el sistema: no ha respondido, y a saber qué dejó hecho.
        if output.code.is_none() {
            return Err(GitProblem::TimedOut.into());
        }
        if output.ok() {
            Ok(output)
        } else {
            Err(self.failure(&output))
        }
    }

    /// Lo que dijo git, sin credenciales, controles ni la ruta de la carpeta personal.
    fn report(&self, text: &str) -> Option<String> {
        let mut text = text.to_owned();
        if let Some(home) = self.home.as_deref().and_then(Path::to_str) {
            text = text.replace(home, "~");
        }
        let text = mask::free_text(&text);
        let text = text.trim();
        let start = text
            .char_indices()
            .rev()
            .nth(MAX_REPORT - 1)
            .map_or(0, |(at, _)| at);
        (!text.is_empty()).then(|| text[start..].to_owned())
    }

    fn failure(&self, output: &Output) -> GitFailure {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        GitFailure {
            problem: classify(&text),
            output: self.report(&text),
        }
    }

    /// Una sola llamada a `git config`; sin nada que encaje sale con 1.
    fn config(&self, repo: &Path) -> GitResult<RepoConfig> {
        let pattern = r"^(filter\..*\.(clean|smudge|process|required)|remote\..*\.(url|pushurl|fetch)|remote\.pushdefault|branch\..*\.(remote|merge|pushremote)|commit\.gpgsign|(user|author)\.(name|email)|merge\..*\.driver)$";
        let output = self.look(Call::new(
            repo,
            ["config", "--show-scope", "-z", "--get-regexp", pattern],
        ))?;
        let mut found = RepoConfig::default();
        let mut outside = BTreeMap::new();
        let mut inside = Vec::new();
        let mut fields = output.stdout.split(|&byte| byte == 0);
        while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
            let entry = String::from_utf8_lossy(entry);
            let (key, value) = entry.split_once('\n').unwrap_or((&entry, "true"));
            if key.starts_with("filter.") {
                if matches!(scope, b"local" | b"worktree") {
                    inside.push(key.to_owned());
                } else {
                    outside.insert(key.to_owned(), value.to_owned());
                }
            }
            if key.starts_with("remote.") && key.rsplit('.').next() == Some("fetch") {
                found.refspecs.push((key.to_owned(), value.to_owned()));
            }
            found.values.insert(key.to_owned(), value.to_owned());
        }
        for key in inside {
            // Vuelve a lo de la persona (p. ej. `git lfs`), o a nada.
            let fallback = if key.ends_with(".required") {
                "false"
            } else {
                ""
            };
            let value = outside
                .get(&key)
                .map_or(fallback, String::as_str)
                .to_owned();
            found.neutral.push((key, value));
        }
        Ok(found)
    }

    /// La carpeta `.git` de verdad (en un *worktree* es otra).
    fn git_dir(repo: &Path) -> Option<PathBuf> {
        let dot = repo.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        let text = String::from_utf8(guard::read_small(&dot, 4096)?).ok()?;
        let target = text.strip_prefix("gitdir:")?.trim();
        Some(repo.join(target))
    }

    /// Lo que está a medias, por las marcas que deja git.
    fn operation(repo: &Path) -> Option<Operation> {
        let dir = Self::git_dir(repo)?;
        let has = |name: &str| dir.join(name).exists();
        let todo = || guard::read_text(&dir.join("sequencer/todo"), guard::MAX_READ);
        if has("rebase-merge") || has("rebase-apply") {
            Some(Operation::Rebase)
        } else if has("MERGE_HEAD") {
            Some(Operation::Merge)
        } else if has("CHERRY_PICK_HEAD") || todo().starts_with("pick ") {
            Some(Operation::CherryPick)
        } else if has("REVERT_HEAD") || todo().starts_with("revert ") {
            Some(Operation::Revert)
        } else {
            None
        }
    }

    /// Que una ruta del repositorio no salga de él por un enlace simbólico en medio.
    fn inside(repo: &Path, path: &str) -> bool {
        let file = repo.join(path);
        let parent = file.parent().unwrap_or(repo);
        match (parent.canonicalize(), repo.canonicalize()) {
            (Ok(parent), Ok(repo)) => parent.starts_with(repo),
            // La carpeta ya no está: no hay nada que leer.
            _ => !parent.exists(),
        }
    }

    fn head(&self, repo: &Path) -> GitResult<Option<String>> {
        let output = self.look(Call::new(repo, ["rev-parse", "-q", "--verify", "HEAD"]))?;
        Ok(output.ok().then(|| output.line()))
    }

    /// El nombre de la rama actual; `None` si no se está en ninguna.
    fn current_branch(&self, repo: &Path) -> GitResult<Option<String>> {
        // Entero: el corto de una rama que se llama como una etiqueta es `heads/…`.
        let output = self.look(Call::new(repo, ["symbolic-ref", "-q", "HEAD"]))?;
        let name = output.line();
        let branch = name.strip_prefix("refs/heads/").filter(|_| output.ok());
        Ok(branch.map(str::to_owned))
    }

    fn exists(&self, repo: &Path, revision: &str) -> GitResult<bool> {
        let revision = format!("{revision}^{{commit}}");
        let args = ["rev-parse", "-q", "--verify", "--end-of-options", &revision];
        Ok(self.look(Call::new(repo, args))?.ok())
    }

    fn available(repo: &Path) -> GitResult<()> {
        if repo.join(".git").exists() {
            Ok(())
        } else {
            Err(GitProblem::RepoUnavailable.into())
        }
    }

    /// Que git vaya a trabajar en este repositorio y no en otro: con su `.git` dañado, se buscaría más arriba.
    fn itself(&self, repo: &Path) -> GitResult<()> {
        Self::available(repo)?;
        let args = ["rev-parse", "--show-toplevel", "--absolute-git-dir"];
        let output = self.read(Call::new(repo, args))?;
        let text = output.line();
        let mut lines = text.lines().map(|line| Path::new(line).canonicalize().ok());
        let top = lines.next().flatten();
        let dir = lines.next().flatten();
        let expected = Self::git_dir(repo).and_then(|dir| dir.canonicalize().ok());
        if top.is_some() && top == repo.canonicalize().ok() && dir == expected {
            Ok(())
        } else {
            Err(GitProblem::RepoUnavailable.into())
        }
    }
}

/// `git status` dice cuánto hay guardado aparte desde la 2.35; antes calla, y no es lo mismo que cero.
fn says_stashes(version: &str) -> bool {
    let mut numbers = version.split('.').map(|part| part.parse::<u32>().ok());
    let major = numbers.next().flatten();
    let minor = numbers.next().flatten();
    major.zip(minor).is_some_and(|known| known >= (2, 35))
}

impl GitCli {
    fn counts_stashes(&self) -> bool {
        self.version().is_some_and(|version| says_stashes(&version))
    }
}

impl GitWorkspace for GitCli {
    fn version(&self) -> Option<String> {
        if let Some(known) = self.version.get() {
            return Some(known.clone());
        }
        let dir = Path::new("/");
        let output = self.look(Call::new(dir, ["--version"])).ok()?;
        let line = output.ok().then(|| output.line())?;
        let version = line.trim_start_matches("git version ").to_owned();
        Some(self.version.get_or_init(|| version).clone())
    }

    fn summary(&self, repo: &Path) -> RepoSummary {
        self.read_summary(repo)
    }

    fn state(&self, repo: &Path) -> GitResult<RepoState> {
        self.itself(repo)?;
        self.read_state(repo)
    }

    fn history(
        &self,
        repo: &Path,
        limit: u32,
        path: Option<&str>,
        focused: bool,
    ) -> GitResult<History> {
        Self::available(repo)?;
        self.read_history(repo, limit, path, focused)
    }

    fn commit(&self, repo: &Path, sha: &str) -> GitResult<LocalCommitDetail> {
        Self::available(repo)?;
        self.read_commit(repo, sha)
    }

    fn diff(&self, repo: &Path, area: Area, path: &str, spaces: bool) -> GitResult<FileDiff> {
        Self::available(repo)?;
        self.read_diff(repo, area, path, spaces)
    }

    fn blame(&self, repo: &Path, path: &str) -> GitResult<Blame> {
        Self::available(repo)?;
        self.read_blame(repo, path)
    }

    fn act(&self, repo: &Path, action: &GitAction, cancel: &AtomicBool) -> GitResult<()> {
        self.itself(repo)?;
        self.perform(repo, action, cancel)
    }

    fn clone_into(&self, url: &str, target: &Path, cancel: &AtomicBool) -> GitResult<()> {
        self.perform_clone(url, target, cancel)
    }

    fn find(&self, folder: &Path) -> Found {
        find::repositories(folder)
    }

    fn rebase_plan(&self, repo: &Path, base: &str) -> GitResult<RebasePlan> {
        self.itself(repo)?;
        self.read_plan(repo, base)
    }

    fn conflict(&self, repo: &Path, path: &str) -> GitResult<ConflictFile> {
        self.itself(repo)?;
        self.read_conflict(repo, path)
    }

    fn preview_merge(&self, repo: &Path, branch: &str) -> GitResult<MergePreview> {
        self.itself(repo)?;
        self.read_preview(repo, branch)
    }

    fn compare(
        &self,
        repo: &Path,
        from: &str,
        to: Option<&str>,
        spaces: bool,
    ) -> GitResult<Compare> {
        self.itself(repo)?;
        self.read_compare(repo, from, to, spaces)
    }

    fn commit_help(&self, repo: &Path) -> GitResult<CommitHelp> {
        self.itself(repo)?;
        self.read_commit_help(repo)
    }

    fn pull_preview(&self, repo: &Path, base: &str) -> GitResult<PullPreview> {
        self.itself(repo)?;
        self.read_pull(repo, base)
    }

    fn images(
        &self,
        repo: &Path,
        source: &ImageSource,
        path: &str,
        previous: Option<&str>,
    ) -> GitResult<ImagePair> {
        self.itself(repo)?;
        self.read_images(repo, source, path, previous)
    }

    fn init(&self, target: &Path, cancel: &AtomicBool) -> GitResult<()> {
        self.create(target, cancel)
    }

    fn lost_commits(&self, repo: &Path) -> GitResult<LostCommits> {
        self.itself(repo)?;
        self.read_lost(repo)
    }

    fn search_code(&self, repo: &Path, text: &str) -> GitResult<CodeSearch> {
        self.itself(repo)?;
        self.find_code(repo, text, patches::MAX_SEARCHED)
    }

    fn save_patch(&self, repo: &Path, sha: &str, folder: &Path) -> GitResult<String> {
        self.itself(repo)?;
        self.export_patch(repo, sha, folder)
    }

    fn apply_patch(&self, repo: &Path, file: &Path, cancel: &AtomicBool) -> GitResult<()> {
        self.itself(repo)?;
        self.import_patch(repo, file, cancel)
    }

    fn add_worktree(
        &self,
        repo: &Path,
        branch: &str,
        parent: &Path,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        self.itself(repo)?;
        self.create_worktree(repo, branch, parent, cancel)
    }

    fn worktree_folder(&self, repo: &Path, id: &str) -> GitResult<PathBuf> {
        self.itself(repo)?;
        self.find_worktree(repo, id)
    }

    fn rewind(&self, repo: &Path, rewind: &Rewind, cancel: &AtomicBool) -> GitResult<()> {
        self.itself(repo)?;
        self.apply_rewind(repo, rewind, cancel)
    }

    fn review(&self, repo: &Path, scope: ReviewScope) -> GitResult<Review> {
        self.itself(repo)?;
        self.read_review(repo, scope)
    }

    fn packages(&self, repo: &Path) -> GitResult<Declared> {
        self.itself(repo)?;
        self.read_packages(repo)
    }
}
