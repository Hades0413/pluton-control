//! Unir en un cambio, copiar varios commits, devolver un archivo, ignorar y deshacer.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use pluton_domain::git::parse::BACKUP_PREFIX;
use pluton_domain::git::{
    FileState, GitFailure, GitProblem, GitResult, IgnoreScope, Rewind, RewindMode,
};

use super::act::refused;
use super::guard::{MAX_READ, WRITTEN, Writes, read_small, same_shape, write_whole};
use super::{Call, GitCli};

/// Lo que en un `.gitignore` significa otra cosa.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    // Los espacios del final se ignoran si no van escapados.
    let spaces = out.len() - out.trim_end_matches(' ').len();
    out.truncate(out.len() - spaces);
    out.push_str(&"\\ ".repeat(spaces));
    out
}

fn ignore_line(path: &str, scope: IgnoreScope) -> GitResult<String> {
    let path = path.trim_end_matches('/');
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    Ok(match scope {
        IgnoreScope::File => format!("/{}", escaped(path)),
        IgnoreScope::Extension => match name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
                format!("*.{}", escaped(extension))
            }
            _ => return refused(GitProblem::Invalid),
        },
        IgnoreScope::Folder if folder.is_empty() => return refused(GitProblem::Invalid),
        IgnoreScope::Folder => format!("/{}/", escaped(folder)),
    })
}

/// El contenido con una línea más, con sus saltos de línea y acabando como acababa; `None` si ya estaba.
fn with_line(content: &[u8], line: &str) -> Option<Vec<u8>> {
    let there = content
        .split(|&byte| byte == b'\n')
        .any(|each| each.strip_suffix(b"\r").unwrap_or(each) == line.as_bytes());
    if there {
        return None;
    }
    let eol: &[u8] = if content.windows(2).any(|pair| pair == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let mut out = content.to_vec();
    let open = !out.is_empty() && !out.ends_with(b"\n");
    if open {
        out.extend_from_slice(eol);
    }
    out.extend_from_slice(line.as_bytes());
    if !open {
        out.extend_from_slice(eol);
    }
    Some(out)
}

impl GitCli {
    pub(super) fn squash_merge(
        &self,
        repo: &Path,
        branch: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        Self::nothing_going_on(repo)?;
        let status = self.full_status(repo)?;
        if !status.conflicts.is_empty() {
            return refused(GitProblem::Conflicts);
        }
        // Lo que ya estuviera preparado se mezclaría con lo de la otra rama.
        if !status.staged.is_empty() || status.head.is_none() {
            return refused(GitProblem::DirtyTree);
        }
        let full = self.branch_ref(repo, branch)?;
        self.keep_ignored_merging(repo, &full)?;
        // Sin `MERGE_HEAD` no hay «dejarlo como estaba»: con conflictos no se empieza.
        let preview = self.preview_of(repo, &full)?;
        if !preview.known {
            return refused(GitProblem::NotPossible);
        }
        if !preview.conflicts.is_empty() {
            return Err(GitFailure {
                problem: GitProblem::Conflicts,
                output: Some(preview.conflicts.join("\n")),
            });
        }
        if preview.incoming == 0 {
            return refused(GitProblem::NothingToCommit);
        }
        let args = [
            "merge",
            "--squash",
            "--ff",
            "--no-autostash",
            "--no-overwrite-ignore",
            &full,
        ];
        self.apply(repo, args, cancel)
    }

    pub(super) fn cherry_pick_many(
        &self,
        repo: &Path,
        shas: &[String],
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        Self::nothing_going_on(repo)?;
        for sha in shas {
            self.commit_exists(repo, sha)?;
        }
        let mut args = vec!["rev-list", "--no-walk", "--min-parents=2"];
        args.extend(shas.iter().map(String::as_str));
        args.push("--");
        if !self.read(Call::new(repo, args))?.stdout.is_empty() {
            return refused(GitProblem::NotPossible);
        }
        let mut writes = Writes::default();
        self.touched_by(repo, shas, false, WRITTEN, &mut writes)?;
        self.keep_ignored(repo, &writes)?;
        let mark = self.comment_mark(repo, shas, false)?;
        let mut args = vec!["-c", &mark, "cherry-pick"];
        args.extend(shas.iter().map(String::as_str));
        self.starting(repo, || self.apply(repo, args, cancel))
    }

    pub(super) fn restore_file(
        &self,
        repo: &Path,
        sha: &str,
        path: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        self.commit_exists(repo, sha)?;
        let args = ["ls-tree", "-z", "--full-tree", sha];
        let tree = self.read(Call::new(repo, args).paths([path]))?;
        let record = String::from_utf8_lossy(&tree.stdout).into_owned();
        // `modo tipo sha\truta\0`.
        let Some((meta, name)) = record.trim_end_matches('\0').split_once('\t') else {
            return refused(GitProblem::Changed);
        };
        let mut parts = meta.split(' ');
        let (mode, kind, blob) = (parts.next(), parts.next(), parts.next());
        let (Some(mode), Some("blob"), Some(blob)) = (mode, kind, blob) else {
            return refused(GitProblem::Changed);
        };
        if name != path {
            return refused(GitProblem::Changed);
        }
        if !matches!(mode, "100644" | "100755") {
            return refused(GitProblem::NotPossible);
        }
        let file = repo.join(path);
        let odd = file.symlink_metadata().is_ok_and(|found| !found.is_file());
        if odd || !same_shape(repo, path) || !Self::inside(repo, path) {
            return refused(GitProblem::DirtyTree);
        }
        self.nothing_hidden(repo, [path])?;
        let status = self.full_status(repo)?;
        if status.conflicts.iter().any(|each| each.path == path) {
            return refused(GitProblem::Conflicts);
        }
        let unstaged = status.unstaged.iter().find(|each| each.path == path);
        let changed = unstaged.is_some() || status.staged.iter().any(|each| each.path == path);
        let untracked = unstaged.is_some_and(|each| each.status == FileState::Untracked);
        // Uno ignorado no sale en `status` y no habría copia.
        let mut writes = Writes::default();
        writes.add(path);
        self.keep_ignored(repo, &writes)?;
        // Sin nada en el disco no hay nada que perder: lo preparado no se toca.
        if changed && file.symlink_metadata().is_ok() {
            // Con un `git add -N` de por medio git no puede guardar ninguna copia.
            if status
                .unstaged
                .iter()
                .any(|each| each.status == FileState::Added)
            {
                return refused(GitProblem::NotPossible);
            }
            if untracked {
                let message = format!("{BACKUP_PREFIX}{path}");
                let args = ["stash", "push", "--include-untracked", "-m", &message];
                self.apply_to(repo, args, [path], cancel)?;
            } else {
                self.keep_change(repo, path, blob, cancel)?;
            }
        }
        let source = format!("--source={sha}");
        let args = ["restore", "--no-recurse-submodules", &source, "--worktree"];
        self.apply_to(repo, args, [path], cancel)
    }

    pub(super) fn ignore(
        &self,
        repo: &Path,
        path: &str,
        scope: IgnoreScope,
        untrack: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let line = ignore_line(path, scope)?;
        let file = repo.join(".gitignore");
        let content = match file.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            // Un enlace se sustituiría o llevaría fuera: no se toca.
            Ok(found) if found.is_file() => {
                Some(read_small(&file, MAX_READ).ok_or(GitProblem::NotPossible)?)
            }
            _ => return refused(GitProblem::NotPossible),
        };
        if untrack {
            // Quitarlo del índice daría el conflicto por resuelto, borrándolo.
            let status = self.full_status(repo)?;
            if status.conflicts.iter().any(|each| each.path == path) {
                return refused(GitProblem::Conflicts);
            }
            // Git se niega si lo preparado no está ni en el disco ni en el último commit.
            let args = ["rm", "--cached", "-q", "--ignore-unmatch"];
            self.apply_to(repo, args, [path], cancel)?;
        }
        match with_line(content.as_deref().unwrap_or_default(), &line) {
            Some(new) => write_whole(&file, content.as_deref(), &new, 0o644),
            None => Ok(()),
        }
    }

    /// Que la referencia siga donde estaba.
    fn still_at(&self, repo: &Path, name: &str, sha: &str) -> GitResult<()> {
        let full = format!("refs/heads/{name}");
        let found = self.look(Call::new(repo, ["rev-parse", "-q", "--verify", &full]))?;
        if found.ok() && found.line() == sha {
            Ok(())
        } else {
            refused(GitProblem::Changed)
        }
    }

    fn switch_to(
        &self,
        repo: &Path,
        branch: Option<&str>,
        sha: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        if let Some(branch) = branch {
            self.still_at(repo, branch, sha)?;
        } else {
            self.commit_exists(repo, sha)?;
        }
        self.keep_ignored_from(repo, sha)?;
        let mut args = vec![
            "switch",
            "--no-recurse-submodules",
            "--no-overwrite-ignore",
            "--no-guess",
        ];
        match branch {
            Some(branch) => args.push(branch),
            None => args.extend_from_slice(&["--detach", sha]),
        }
        self.apply(repo, args, cancel)
    }

    fn reset_back(
        &self,
        repo: &Path,
        mode: RewindMode,
        from: Option<&str>,
        to: Option<&str>,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        Self::nothing_going_on(repo)?;
        if self.head(repo)?.as_deref() != from {
            return refused(GitProblem::Changed);
        }
        let Some(to) = to else {
            // Volver a no tener ningún commit: solo la referencia, y solo si hay rama.
            let (Some(from), Some(_), RewindMode::Soft) = (from, self.current_branch(repo)?, mode)
            else {
                return refused(GitProblem::NotPossible);
            };
            return self.apply(repo, ["update-ref", "-d", "HEAD", from], cancel);
        };
        self.commit_exists(repo, to)?;
        let flag = match mode {
            RewindMode::Soft => "--soft",
            RewindMode::Mixed => "--mixed",
            RewindMode::Keep => "--keep",
        };
        if mode != RewindMode::Soft {
            // Los dos rehacen el índice: lo preparado después se perdería.
            if !self.full_status(repo)?.staged.is_empty() {
                return refused(GitProblem::DirtyTree);
            }
            if mode == RewindMode::Keep {
                self.keep_ignored_from(repo, to)?;
            }
        }
        let args = ["reset", "-q", "--no-recurse-submodules", flag, to];
        self.apply(repo, args, cancel).map_err(|mut failure| {
            // Con `--keep` git se niega si pisaría algo sin guardar.
            if mode == RewindMode::Keep && failure.problem == GitProblem::Failed {
                failure.problem = GitProblem::DirtyTree;
            }
            failure
        })
    }

    pub(super) fn apply_rewind(
        &self,
        repo: &Path,
        rewind: &Rewind,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        Self::nothing_going_on(repo)?;
        match rewind {
            Rewind::Reset { mode, from, to } => {
                self.reset_back(repo, *mode, from.as_deref(), to.as_deref(), cancel)
            }
            Rewind::Switch { branch, sha } => self.switch_to(repo, branch.as_deref(), sha, cancel),
            Rewind::CreateBranch {
                name,
                sha,
                upstream,
                switch,
            } => {
                if self.exists(repo, &format!("refs/heads/{name}"))? {
                    return refused(GitProblem::BranchExists);
                }
                self.commit_exists(repo, sha)?;
                if *switch {
                    self.keep_ignored_from(repo, sha)?;
                }
                let full = format!("refs/heads/{name}");
                self.apply(repo, ["update-ref", &full, sha, ""], cancel)?;
                if let Some(upstream) = upstream {
                    // Si ya no existe en el remoto, la rama vuelve sin él.
                    let set = format!("--set-upstream-to={upstream}");
                    self.apply(repo, ["branch", &set, name], cancel).ok();
                }
                if *switch {
                    self.switch_to(repo, Some(name), sha, cancel)?;
                }
                Ok(())
            }
            Rewind::DeleteBranch {
                name,
                sha,
                switch_to,
            } => {
                self.still_at(repo, name, sha)?;
                let full = format!("refs/heads/{name}");
                if let Some((branch, target)) = switch_to {
                    self.switch_to(repo, branch.as_deref(), target, cancel)?;
                }
                // Ni la actual ni una abierta en otra carpeta.
                let args = ["for-each-ref", "--format=%(HEAD)%(worktreepath)", &full];
                let open = self.read(Call::new(repo, args))?;
                if !open.line().trim().is_empty() {
                    return refused(GitProblem::NotPossible);
                }
                // `branch` se niega además si otra carpeta la está recolocando.
                self.apply(repo, ["branch", "-D", name], cancel)
                    .map_err(|mut failure| {
                        if failure.problem == GitProblem::Failed {
                            failure.problem = GitProblem::NotPossible;
                        }
                        failure
                    })
            }
            Rewind::RenameBranch { from, to, sha } => {
                self.still_at(repo, from, sha)?;
                self.apply(repo, ["branch", "-m", from, to], cancel)
            }
        }
    }
}
