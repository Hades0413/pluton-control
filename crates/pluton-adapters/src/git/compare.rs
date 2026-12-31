//! Mirar sin tocar: qué pasaría al mezclar, qué cambia entre dos sitios y qué commits se han quedado sueltos.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use pluton_domain::diff::NoDiff;
use pluton_domain::git::parse;
use pluton_domain::git::tools::LostCommit;
use pluton_domain::git::{Compare, GitProblem, GitResult, LostCommits, MergePreview};
use pluton_domain::mask;

use super::act::refused;
use super::conflict::Scratch;
use super::guard::read_text;
use super::read::{MAX_COMMIT_PATCH, changed_files, one_line};
use super::{Call, GitCli};

/// Sueltos que se enseñan como mucho.
const MAX_LOST: usize = 100;
/// Puntas que se miran como mucho.
const MAX_TIPS: usize = 1000;
/// Entradas de los registros que se miran.
const MAX_REFLOG: usize = 5000;

impl GitCli {
    /// La carpeta común del repositorio (en una carpeta de trabajo enlazada, la de la principal).
    pub(super) fn common_dir(repo: &Path) -> Option<PathBuf> {
        let dir = Self::git_dir(repo)?;
        let common = read_text(&dir.join("commondir"), 4096);
        Some(match common.trim() {
            "" => dir,
            common => dir.join(common),
        })
    }

    /// `(solo en `left`, solo en `right`)`.
    fn counts(&self, repo: &Path, left: &str, right: &str) -> GitResult<(u32, u32)> {
        let range = format!("{left}...{right}");
        let args = ["rev-list", "--left-right", "--count", &range, "--"];
        let line = self.read(Call::new(repo, args))?.line();
        let mut parts = line.split_whitespace().map(str::parse);
        match (parts.next(), parts.next()) {
            (Some(Ok(left)), Some(Ok(right))) => Ok((left, right)),
            _ => refused(GitProblem::Failed),
        }
    }

    pub(super) fn read_preview(&self, repo: &Path, branch: &str) -> GitResult<MergePreview> {
        let other = self.branch_ref(repo, branch)?;
        self.preview_of(repo, &other)
    }

    /// Mezcla en una carpeta de objetos aparte, que se borra: el repositorio no cambia.
    pub(super) fn preview_of(&self, repo: &Path, other: &str) -> GitResult<MergePreview> {
        if self.head(repo)?.is_none() {
            return refused(GitProblem::NotPossible);
        }
        let (own, incoming) = self.counts(repo, "HEAD", other)?;
        let unknown = MergePreview {
            known: false,
            incoming,
            own,
            conflicts: Vec::new(),
        };
        let config = self.config(repo)?;
        // Un controlador de mezcla es un programa: mirando no se ejecuta, y sin él la respuesta no valdría.
        if config.values.keys().any(|key| key.starts_with("merge.")) {
            return Ok(unknown);
        }
        let objects = Self::common_dir(repo)
            .map(|dir| dir.join("objects"))
            .and_then(|dir| fs::canonicalize(dir).ok())
            .ok_or(GitProblem::RepoUnavailable)?;
        let scratch = Scratch::new()?;
        let args = [
            "merge-tree",
            "--write-tree",
            "-z",
            "--name-only",
            "HEAD",
            other,
        ];
        let call = Call::new(repo, args)
            .with(&config.neutral)
            .env("GIT_OBJECT_DIRECTORY", scratch.0.as_os_str())
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects.into_os_string());
        let merged = self.look(call)?;
        // 0: limpia; 1: con conflictos. Otra cosa: este git no sabe o no se puede comprobar.
        if !matches!(merged.code, Some(0 | 1)) || merged.truncated {
            return Ok(unknown);
        }
        let mut conflicts: Vec<String> = merged
            .stdout
            .split(|&byte| byte == 0)
            // El primero es el árbol.
            .skip(1)
            .take_while(|name| !name.is_empty())
            .map(|name| mask::path(&String::from_utf8_lossy(name)))
            .collect();
        conflicts.dedup();
        if merged.code == Some(1) && conflicts.is_empty() {
            return Ok(unknown);
        }
        Ok(MergePreview {
            known: true,
            conflicts,
            ..unknown
        })
    }

    /// Si la carpeta cambia justo mientras se lee, se prueba otra vez.
    pub(super) fn read_compare(
        &self,
        repo: &Path,
        from: &str,
        to: Option<&str>,
        spaces: bool,
    ) -> GitResult<Compare> {
        match self.compare_once(repo, from, to, spaces) {
            Err(failure) if failure.problem == GitProblem::Changed => {
                self.compare_once(repo, from, to, spaces)
            }
            done => done,
        }
    }

    fn compare_once(
        &self,
        repo: &Path,
        from: &str,
        to: Option<&str>,
        spaces: bool,
    ) -> GitResult<Compare> {
        self.commit_exists(repo, from)?;
        if let Some(to) = to {
            self.commit_exists(repo, to)?;
        }
        let config = self.config(repo)?;
        // Lo crudo y los parches de una sola vez: así cada trozo es de su archivo aunque algo cambie mientras tanto.
        let diff = |how: &[&str]| {
            let mut args = vec![
                "diff",
                "-z",
                "-M",
                "-U3",
                "--no-ext-diff",
                "--no-textconv",
                "--submodule=short",
                "--ignore-submodules=dirty",
            ];
            args.extend_from_slice(how);
            args.push(from);
            args.extend(to);
            args.push("--");
            self.read(
                Call::new(repo, args)
                    .with(&config.neutral)
                    .cap(MAX_COMMIT_PATCH),
            )
        };
        // La carpeta puede cambiar entre lecturas: sin la misma lista antes y después, no se sabe de quién es cada trozo.
        let before = (!spaces && to.is_none())
            .then(|| diff(&["--raw"]))
            .transpose()?;
        let output = if spaces {
            diff(&["--patch-with-raw"])?
        } else {
            diff(&["--patch-with-raw", "--ignore-all-space"])?
        };
        let split = output.stdout.windows(2).position(|pair| pair == [0, 0]);
        let (raw, patches) = match split {
            Some(at) => (&output.stdout[..=at], &output.stdout[at + 2..]),
            None => (&output.stdout[..], &[][..]),
        };
        // Un git reciente ni nombra lo que solo cambia en espacios: la lista entera se pide aparte.
        let listed = if spaces {
            None
        } else {
            Some(diff(&["--raw"])?)
        };
        if let (Some(before), Some(listed)) = (&before, &listed)
            && before.stdout != listed.stdout
        {
            return refused(GitProblem::Changed);
        }
        let raw = listed.as_ref().map_or(raw, |listed| &listed.stdout[..]);
        let truncated = output.truncated || listed.as_ref().is_some_and(|listed| listed.truncated);
        // Con conflictos los trozos no van uno por archivo: se podría enseñar el de otro.
        if parse::raw(raw).iter().any(|entry| entry.status == 'U') {
            return refused(GitProblem::NotPossible);
        }
        let (files, more_files) = changed_files(
            raw,
            patches,
            truncated,
            if spaces {
                NoDiff::TooLarge
            } else {
                NoDiff::OnlySpaces
            },
        );
        let (behind, ahead) = self.counts(repo, from, to.unwrap_or("HEAD"))?;
        Ok(Compare {
            files,
            more_files,
            ahead,
            behind,
        })
    }

    pub(super) fn read_lost(&self, repo: &Path) -> GitResult<LostCommits> {
        let empty = LostCommits {
            commits: Vec::new(),
            truncated: false,
        };
        let count = format!("-n{MAX_REFLOG}");
        let args = [
            "log",
            "-g",
            "--format=%H",
            &count,
            "HEAD",
            "--branches",
            "--",
        ];
        let logged = self.look(Call::new(repo, args))?;
        if !logged.ok() || logged.stdout.is_empty() {
            return Ok(empty);
        }
        // Lo guardado aparte no está perdido, aunque solo lo recuerde su registro.
        let stashed = self.read(Call::new(repo, ["stash", "list", "--format=%H"]))?;
        let stashed = String::from_utf8_lossy(&stashed.stdout).into_owned();
        let mut args = vec![
            "rev-list",
            "--parents",
            "--ignore-missing",
            &count,
            "--stdin",
            "--not",
            "--all",
        ];
        args.extend(stashed.lines());
        let listed = self.read(Call::new(repo, args).input(logged.stdout.clone()))?;
        let listed_text = String::from_utf8_lossy(&listed.stdout).into_owned();
        let parents: HashSet<&str> = listed_text
            .lines()
            .flat_map(|line| line.split(' ').skip(1))
            .collect();
        let tips: Vec<&str> = listed_text
            .lines()
            .filter_map(|line| line.split(' ').next())
            .filter(|sha| !parents.contains(sha))
            .take(MAX_TIPS)
            .collect();
        if tips.is_empty() {
            return Ok(empty);
        }
        // Sin `-n`: con él, git ignora `--no-walk` y saldrían también los de debajo.
        let mut args = vec!["log", "--no-walk=sorted", "-z", parse::LOG_FORMAT];
        args.extend_from_slice(&tips);
        args.push("--");
        let shown = self.read(Call::new(repo, args))?;
        let mut entries = parse::log(&shown.stdout);
        let truncated = entries.len() > MAX_LOST || listed.truncated || logged.truncated;
        entries.truncate(MAX_LOST);
        Ok(LostCommits {
            commits: entries
                .into_iter()
                .map(|entry| LostCommit {
                    message: mask::commit_message(&entry.message).trim_end().to_owned(),
                    author: one_line(&entry.author),
                    sha: entry.sha,
                    date: entry.date,
                })
                .collect(),
            truncated,
        })
    }
}
