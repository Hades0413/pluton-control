//! Las otras carpetas de trabajo del repositorio. Quitar una borra su carpeta, así que ante cualquier cosa que solo
//! esté allí se niega (git, sin `--force`, borraría sin avisar lo que está ignorado).

use std::ffi::OsString;
use std::fmt::Write as _;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use pluton_domain::git::{GitFailure, GitProblem, GitResult, Worktree, folder_name, shown_folder};
use pluton_domain::mask;
use sha2::{Digest, Sha256};

use super::act::refused;
use super::guard::read_text;
use super::{Call, GitCli};

/// Ignorados que se nombran como mucho.
const MAX_LISTED: usize = 20;

/// Una carpeta de trabajo tal como la cuenta git.
struct Listed {
    path: PathBuf,
    head: Option<String>,
    branch: Option<String>,
    locked: bool,
    prunable: bool,
}

fn id_of(path: &Path) -> String {
    let mut id = String::with_capacity(32);
    for byte in Sha256::digest(path.as_os_str().as_bytes()).iter().take(16) {
        // Escribir en un `String` no falla.
        write!(id, "{byte:02x}").ok();
    }
    id
}

fn same_folder(one: &Path, other: &Path) -> bool {
    matches!((one.canonicalize(), other.canonicalize()), (Ok(one), Ok(other)) if one == other)
}

impl GitCli {
    /// La principal va la primera.
    fn listed_worktrees(&self, repo: &Path) -> GitResult<Vec<Listed>> {
        let args = ["worktree", "list", "--porcelain", "-z"];
        let output = self.read(Call::new(repo, args))?;
        let mut found: Vec<Listed> = Vec::new();
        for field in output.stdout.split(|&byte| byte == 0) {
            if let Some(path) = field.strip_prefix(b"worktree ") {
                found.push(Listed {
                    path: PathBuf::from(OsString::from_vec(path.to_vec())),
                    head: None,
                    branch: None,
                    locked: false,
                    prunable: false,
                });
                continue;
            }
            let Some(last) = found.last_mut() else {
                continue;
            };
            let text = String::from_utf8_lossy(field);
            let (key, value) = text.split_once(' ').unwrap_or((&text, ""));
            match key {
                "HEAD" => last.head = Some(value.to_owned()),
                "branch" => {
                    last.branch = Some(value.trim_start_matches("refs/heads/").to_owned());
                }
                "locked" => last.locked = true,
                "prunable" => last.prunable = true,
                _ => {}
            }
        }
        Ok(found)
    }

    /// Vacío si solo hay una; sin carpetas enlazadas no se lanza nada.
    pub(super) fn worktrees(&self, repo: &Path) -> GitResult<Vec<Worktree>> {
        let linked = Self::common_dir(repo)
            .and_then(|dir| dir.join("worktrees").read_dir().ok())
            .is_some_and(|mut entries| entries.next().is_some());
        if !linked {
            return Ok(Vec::new());
        }
        let listed = self.listed_worktrees(repo)?;
        if listed.len() < 2 {
            return Ok(Vec::new());
        }
        Ok(listed
            .into_iter()
            .enumerate()
            .map(|(number, each)| Worktree {
                id: id_of(&each.path),
                name: folder_name(&each.path),
                folder: shown_folder(&each.path, self.home.as_deref()),
                branch: each.branch.map(|branch| mask::path(&branch)),
                current: same_folder(&each.path, repo),
                main: number == 0,
                locked: each.locked,
                missing: each.prunable || !each.path.exists(),
            })
            .collect())
    }

    /// Que la carpeta sea de verdad de este repositorio: lo que dice git sale de archivos que se pueden falsear.
    fn belongs(repo: &Path, path: &Path, main: bool) -> bool {
        let Some(common) = Self::common_dir(repo).and_then(|dir| dir.canonicalize().ok()) else {
            return false;
        };
        let Some(dir) = Self::git_dir(path).and_then(|dir| dir.canonicalize().ok()) else {
            return false;
        };
        if main {
            dir == common
        } else {
            dir.parent() == Some(common.join("worktrees").as_path())
        }
    }

    fn pick_worktree(&self, repo: &Path, id: &str) -> GitResult<(usize, Listed)> {
        self.listed_worktrees(repo)?
            .into_iter()
            .enumerate()
            .find(|(_, each)| id_of(&each.path) == id)
            .ok_or_else(|| GitProblem::Changed.into())
    }

    pub(super) fn find_worktree(&self, repo: &Path, id: &str) -> GitResult<PathBuf> {
        let (number, found) = self.pick_worktree(repo, id)?;
        if !Self::belongs(repo, &found.path, number == 0) {
            return refused(GitProblem::RepoUnavailable);
        }
        Ok(found.path)
    }

    pub(super) fn create_worktree(
        &self,
        repo: &Path,
        branch: &str,
        parent: &Path,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        self.commit_exists(repo, &format!("refs/heads/{branch}"))?;
        let listed = self.listed_worktrees(repo)?;
        let main = listed.first().ok_or(GitProblem::Failed)?;
        let name = format!("{}-{}", folder_name(&main.path), branch.replace('/', "-"));
        let target = parent.join(name);
        // Nunca sobre algo que ya exista; y la rama no puede estar en dos sitios.
        if target.symlink_metadata().is_ok()
            || listed
                .iter()
                .any(|each| each.branch.as_deref() == Some(branch))
        {
            return refused(GitProblem::NotPossible);
        }
        let args: [&std::ffi::OsStr; 5] = [
            "worktree".as_ref(),
            "add".as_ref(),
            "--".as_ref(),
            target.as_os_str(),
            branch.as_ref(),
        ];
        self.whole(Call::new(repo, args), cancel).map(drop)
    }

    /// Lo que se perdería al borrar la carpeta.
    fn only_there(&self, folder: &Path) -> GitResult<()> {
        self.itself(folder)?;
        if Self::operation(folder).is_some() {
            return refused(GitProblem::NotPossible);
        }
        let status = self.full_status(folder)?;
        if !status.staged.is_empty() || !status.unstaged.is_empty() || !status.conflicts.is_empty()
        {
            return refused(GitProblem::DirtyTree);
        }
        self.nothing_hidden(folder, [])?;
        let args = [
            "ls-files",
            "-o",
            "-i",
            "--exclude-standard",
            "--directory",
            "-z",
        ];
        let ignored = self.read(Call::new(folder, args))?;
        let names: Vec<String> = ignored
            .stdout
            .split(|&byte| byte == 0)
            .filter(|name| !name.is_empty())
            .take(MAX_LISTED)
            .map(|name| mask::path(&String::from_utf8_lossy(name)))
            .collect();
        if names.is_empty() {
            Ok(())
        } else {
            Err(GitFailure {
                problem: GitProblem::IgnoredFiles,
                output: Some(names.join("\n")),
            })
        }
    }

    pub(super) fn remove_worktree(
        &self,
        repo: &Path,
        id: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let (number, found) = self.pick_worktree(repo, id)?;
        if number == 0 || found.locked || same_folder(&found.path, repo) {
            return refused(GitProblem::NotPossible);
        }
        // Sin rama, sus commits solo los recuerda esa carpeta.
        if found.branch.is_none() {
            let head = found.head.as_deref().unwrap_or_default();
            let contains = format!("--contains={head}");
            let args = [
                "for-each-ref",
                "--count=1",
                &contains,
                "--format=%(refname)",
            ];
            if self.read(Call::new(repo, args))?.stdout.is_empty() {
                return refused(GitProblem::NotPossible);
            }
        }
        if found.path.symlink_metadata().is_ok() {
            if !Self::belongs(repo, &found.path, false) {
                return refused(GitProblem::NotPossible);
            }
            self.only_there(&found.path)?;
        } else {
            // La carpeta no está (quizá un disco sin montar): solo se olvida si no había nada a medias allí.
            let admin = Self::common_dir(repo).map(|dir| dir.join("worktrees"));
            let busy = admin
                .and_then(|dir| dir.read_dir().ok())
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| {
                    let dir = entry.path();
                    Path::new(read_text(&dir.join("gitdir"), 8192).trim_end_matches('\n')).parent()
                        == Some(found.path.as_path())
                        && ["rebase-merge", "rebase-apply", "MERGE_HEAD", "sequencer"]
                            .iter()
                            .any(|name| dir.join(name).exists())
                });
            if busy {
                return refused(GitProblem::NotPossible);
            }
        }
        let args: [&std::ffi::OsStr; 4] = [
            "worktree".as_ref(),
            "remove".as_ref(),
            "--".as_ref(),
            found.path.as_os_str(),
        ];
        self.whole(Call::new(repo, args), cancel).map(drop)
    }
}
