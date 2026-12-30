//! Recolocar a mano. El plan que ejecuta git solo lleva órdenes fijas y sha: ni mensajes, ni nombres, ni rutas. Los
//! mensajes van en archivos de una carpeta propia dentro del directorio de git, que sigue ahí si se para a medias.

use std::collections::HashSet;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use pluton_domain::git::parse::{self, Status};
use pluton_domain::git::tools::{RebaseBlock, RebaseCommit};
use pluton_domain::git::{
    FileState, GitFailure, GitProblem, GitResult, RebaseChoice, RebasePlan, RebaseStep,
};
use pluton_domain::log::sanitize;
use pluton_domain::mask;

use super::act::{COMMIT_HOOKS, refused};
use super::guard::{MAX_READ, WRITTEN, Writes, read_text};
use super::read::one_line;
use super::{Call, GitCli};

/// Los commits que se ordenan a mano como mucho.
const MAX_PLAN: usize = pluton_domain::git::names::MAX_STEPS;
const FOLDER: &str = "pluton-plan";
/// Lo que escribe la comprobación cuando el commit de arriba no es el esperado.
const MISMATCH: &str = "pluton-check-failed";
/// Lo que identifica a un commit aunque se vuelva a aplicar: cuándo, quién y su título.
const FINGERPRINT: &str = "--format=%at%n%ae%n%s";
/// Fijo: git lo ejecuta con una shell.
const EDITOR: &str = r#"cp -- "$(git rev-parse --git-path pluton-plan/todo)""#;

/// Los que se unen en uno: el primero y los que se le suman.
struct Group<'a> {
    first: &'a RebaseStep,
    joined: Vec<&'a str>,
    /// El mensaje nuevo, si hay que cambiarlo.
    message: Option<Vec<u8>>,
}

/// Algo con lo seguido sin guardar.
fn tracked_changes(status: &Status) -> bool {
    !status.staged.is_empty()
        || !status.conflicts.is_empty()
        || status
            .unstaged
            .iter()
            .any(|file| file.status != FileState::Untracked)
}

impl GitCli {
    /// Del más antiguo al más nuevo, con sus padres.
    fn above(&self, repo: &Path, base: &str) -> GitResult<Vec<parse::LogEntry>> {
        let range = format!("{base}..HEAD");
        let count = format!("-n{}", MAX_PLAN + 1);
        let args = [
            "log",
            "--topo-order",
            "--reverse",
            "-z",
            parse::LOG_FORMAT,
            &count,
            &range,
            "--",
        ];
        Ok(parse::log(&self.read(Call::new(repo, args))?.stdout))
    }

    fn below_head(&self, repo: &Path, base: &str) -> GitResult<bool> {
        let args = ["merge-base", "--is-ancestor", base, "HEAD"];
        Ok(self.look(Call::new(repo, args))?.ok())
    }

    pub(super) fn read_plan(&self, repo: &Path, base: &str) -> GitResult<RebasePlan> {
        self.commit_exists(repo, base)?;
        let blocked = |block| {
            Ok(RebasePlan {
                commits: Vec::new(),
                block: Some(block),
            })
        };
        if self.head(repo)?.is_none() || !self.below_head(repo, base)? {
            return blocked(RebaseBlock::NotBelow);
        }
        let entries = self.above(repo, base)?;
        if entries.is_empty() {
            return blocked(RebaseBlock::Nothing);
        }
        if entries.iter().any(|entry| entry.parents.len() > 1) {
            return blocked(RebaseBlock::Merges);
        }
        if entries.len() > MAX_PLAN {
            return blocked(RebaseBlock::TooMany);
        }
        let config = self.config(repo)?;
        if Self::operation(repo).is_some() || tracked_changes(&self.status(repo, &config)?.0) {
            return blocked(RebaseBlock::Busy);
        }
        let range = format!("{base}..HEAD");
        let args = ["rev-list", &range, "--not", "--remotes", "--"];
        let local = self.read(Call::new(repo, args))?;
        let local = String::from_utf8_lossy(&local.stdout).into_owned();
        let local: HashSet<&str> = local.lines().collect();
        let commits = entries
            .into_iter()
            .map(|entry| {
                let message = sanitize(&entry.message);
                // Con una credencial se enseña tapado; guardar la marca se rechaza.
                let message = if message.lines().any(mask::known_credential) {
                    mask::free_text(&message)
                } else {
                    message
                };
                RebaseCommit {
                    pushed: !local.contains(entry.sha.as_str()),
                    message: message.trim_end().to_owned(),
                    author: one_line(&entry.author),
                    date: entry.date,
                    sha: entry.sha,
                }
            })
            .collect();
        Ok(RebasePlan {
            commits,
            block: None,
        })
    }

    /// El mensaje tal cual está en el commit.
    fn original_message(&self, repo: &Path, sha: &str) -> GitResult<Vec<u8>> {
        let commit = self.read(Call::new(repo, ["cat-file", "commit", sha]))?;
        let bytes = commit.stdout;
        let split = bytes
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .ok_or(GitProblem::Changed)?;
        // En otra codificación, escribirlo de nuevo lo estropearía.
        if commit.truncated
            || String::from_utf8_lossy(&bytes[..split])
                .lines()
                .any(|line| line.starts_with("encoding "))
        {
            return refused(GitProblem::NotPossible);
        }
        Ok(bytes[split + 2..].to_vec())
    }

    fn groups<'a>(&self, repo: &Path, steps: &'a [RebaseStep]) -> GitResult<Vec<Group<'a>>> {
        let written = |text: &String| -> GitResult<Vec<u8>> {
            // Lo tapado al enseñarlo no se puede guardar.
            if text.contains(mask::MASK) {
                return refused(GitProblem::Invalid);
            }
            Ok(text.clone().into_bytes())
        };
        let mut groups: Vec<Group<'a>> = Vec::new();
        for step in steps {
            match step.choice {
                RebaseChoice::Drop => {}
                RebaseChoice::Pick | RebaseChoice::Reword => groups.push(Group {
                    first: step,
                    joined: Vec::new(),
                    message: step.message.as_ref().map(written).transpose()?,
                }),
                RebaseChoice::Squash | RebaseChoice::Fixup => {
                    let group = groups.last_mut().ok_or(GitProblem::Invalid)?;
                    if step.choice == RebaseChoice::Squash {
                        group.message = Some(if let Some(text) = &step.message {
                            written(text)?
                        } else {
                            // Como hace git: uno detrás de otro, separados por una línea en blanco.
                            let mut whole = match group.message.take() {
                                Some(message) => message,
                                None => self.original_message(repo, &group.first.sha)?,
                            };
                            while whole.ends_with(b"\n") {
                                whole.pop();
                            }
                            whole.extend_from_slice(b"\n\n");
                            whole.extend(self.original_message(repo, &step.sha)?);
                            whole
                        });
                    }
                    group.joined.push(&step.sha);
                }
            }
        }
        Ok(groups)
    }

    fn fingerprint(&self, repo: &Path, sha: &str) -> GitResult<String> {
        let args = ["log", "-1", FINGERPRINT, sha, "--"];
        let shown = self.read(Call::new(repo, args))?;
        let args = ["hash-object", "--stdin", "--no-filters"];
        Ok(self.read(Call::new(repo, args).input(shown.stdout))?.line())
    }

    /// Escribe el plan y los mensajes en una carpeta recién hecha.
    fn write_plan(&self, repo: &Path, steps: &[RebaseStep]) -> GitResult<()> {
        let folder = Self::plan_folder(repo).ok_or(GitProblem::Failed)?;
        let failed = |_| GitFailure::from(GitProblem::Failed);
        if folder.symlink_metadata().is_ok() {
            fs::remove_dir_all(&folder).map_err(failed)?;
        }
        DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .map_err(failed)?;
        let mut todo = String::new();
        for step in steps {
            if step.choice == RebaseChoice::Drop {
                todo.extend(["drop ", &step.sha, "\n"]);
            }
        }
        for (number, group) in self.groups(repo, steps)?.into_iter().enumerate() {
            todo.extend(["pick ", &group.first.sha, "\n"]);
            // Si el primero se quedara en nada, lo demás iría a parar al commit anterior: antes de tocarlo se mira.
            let check = if group.joined.is_empty() && group.message.is_none() {
                None
            } else {
                Some(format!(
                    "exec test \"$(git -c log.showSignature=false log -1 {FINGERPRINT} | git hash-object --stdin \
                     --no-filters)\" = {} || {{ echo {MISMATCH} >&2; exit 1; }}\n",
                    self.fingerprint(repo, &group.first.sha)?
                ))
            };
            todo.extend(check);
            for sha in &group.joined {
                todo.extend(["fixup ", sha, "\n"]);
            }
            if let Some(message) = group.message {
                let name = format!("msg-{number}");
                fs::write(folder.join(&name), message).map_err(failed)?;
                todo.extend([
                    "exec git commit --amend --allow-empty --allow-empty-message --cleanup=whitespace -F \
                     \"$(git rev-parse --git-path ",
                    FOLDER,
                    "/",
                    &name,
                    ")\"\n",
                ]);
            }
        }
        fs::write(folder.join("todo"), todo).map_err(failed)
    }

    fn plan_folder(repo: &Path) -> Option<PathBuf> {
        Self::git_dir(repo).map(|dir| dir.join(FOLDER))
    }

    /// Los mensajes solo hacen falta mientras se está recolocando.
    pub(super) fn forget_plan(repo: &Path) {
        let Some(dir) = Self::git_dir(repo) else {
            return;
        };
        if !dir.join("rebase-merge").exists() {
            fs::remove_dir_all(dir.join(FOLDER)).ok();
        }
    }

    /// Si lo último que se intentó de lo que está a medias fue un `exec`.
    pub(super) fn stopped_at_exec(repo: &Path) -> bool {
        Self::git_dir(repo).is_some_and(|dir| {
            read_text(&dir.join("rebase-merge/done"), MAX_READ)
                .lines()
                .next_back()
                .is_some_and(|line| line.starts_with("exec "))
        })
    }

    /// Un paso que ha fallado: la comprobación propia, un *hook*, la firma o un conflicto.
    pub(super) fn hooked_step(&self, repo: &Path, mut failure: GitFailure) -> GitFailure {
        if failure
            .output
            .as_deref()
            .is_some_and(|text| text.lines().any(|line| line.trim() == MISMATCH))
        {
            failure.problem = GitProblem::NotPossible;
            return failure;
        }
        if matches!(
            failure.problem,
            GitProblem::Conflicts | GitProblem::DirtyTree
        ) {
            failure
        } else {
            self.hooked(repo, &COMMIT_HOOKS, failure)
        }
    }

    pub(super) fn rebase_interactive(
        &self,
        repo: &Path,
        base: &str,
        steps: &[RebaseStep],
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        Self::nothing_going_on(repo)?;
        self.commit_exists(repo, base)?;
        if self.head(repo)?.is_none() || !self.below_head(repo, base)? {
            return refused(GitProblem::Changed);
        }
        let entries = self.above(repo, base)?;
        let there: HashSet<&str> = entries.iter().map(|entry| entry.sha.as_str()).collect();
        let wanted: HashSet<&str> = steps.iter().map(|step| step.sha.as_str()).collect();
        if there != wanted || entries.len() != steps.len() {
            return refused(GitProblem::Changed);
        }
        if entries.iter().any(|entry| entry.parents.len() > 1) {
            return refused(GitProblem::NotPossible);
        }
        if tracked_changes(&self.full_status(repo)?) {
            return refused(GitProblem::DirtyTree);
        }
        // Volver a `base` y aplicar de nuevo escribe lo suyo y lo de cada commit.
        let mut writes = Writes::default();
        self.added_by(repo, base, &mut writes)?;
        let own = [format!("{base}..HEAD")];
        self.touched_by(repo, &own, true, WRITTEN, &mut writes)?;
        self.keep_ignored(repo, &writes)?;
        self.write_plan(repo, steps)?;
        let mark = self.comment_mark(repo, &own, true)?;
        let args = [
            "-c",
            &mark,
            "-c",
            "rebase.updateRefs=false",
            "-c",
            "rebase.missingCommitsCheck=ignore",
            "rebase",
            "-i",
            "--no-autosquash",
            "--no-autostash",
            "--no-rebase-merges",
            "--reschedule-failed-exec",
            "--empty=keep",
            base,
        ];
        let done = self.starting(repo, || {
            let call = Call::new(repo, args).env("GIT_SEQUENCE_EDITOR", EDITOR);
            self.whole(call, cancel)
                .map(drop)
                .map_err(|failure| self.hooked_step(repo, failure))
        });
        Self::forget_plan(repo);
        done
    }
}
