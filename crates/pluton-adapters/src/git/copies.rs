//! Las copias que se hacen antes de descartar, y cómo se recuperan: solo lo descartado y sin pisar nada.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use pluton_domain::commit::is_commit_sha;
use pluton_domain::git::parse::BACKUP_PREFIX;
use pluton_domain::git::{GitProblem, GitResult};

use super::guard::same_shape;
use super::{Call, GitCli};

/// La lista de lo descartado, en el mensaje del commit de la copia.
const LIST: &str = "pluton-paths";
fn refused<T>(problem: GitProblem) -> GitResult<T> {
    Err(problem.into())
}

fn escape(path: &str) -> String {
    path.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unescape(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => out.push(match chars.next() {
                Some('n') => '\n',
                _ => '\\',
            }),
            _ => out.push(c),
        }
    }
    out
}

/// Cómo quedó en el disco cada ruta al descartarla.
#[derive(Clone, PartialEq, Eq)]
enum Left {
    /// Como en el índice.
    Index,
    /// Como en el índice, y la copia la borra: ya estaba borrada.
    Gone,
    /// Con este contenido (un bloque descartado, o un archivo devuelto a otro commit).
    Blob(String),
}

/// El mensaje del commit de una copia de cambios, con la lista de lo descartado: `-` lo borrado del disco (la copia
/// de git no siempre lo recoge), `~blob ` lo que quedó con otro contenido y `+` lo demás.
fn message(title: &str, paths: &[(&str, Left)]) -> String {
    let list: Vec<String> = paths
        .iter()
        .map(|(path, left)| match left {
            Left::Index => format!("+{}", escape(path)),
            Left::Gone => format!("-{}", escape(path)),
            Left::Blob(blob) => format!("~{blob} {}", escape(path)),
        })
        .collect();
    format!("{title}\n\n{LIST}\n{}", list.join("\n"))
}

/// Las rutas de la lista y cómo quedaron.
fn listed(commit: &str) -> Vec<(Left, String)> {
    commit
        .lines()
        .skip_while(|line| *line != LIST)
        .skip(1)
        .filter_map(|line| {
            let (sign, path) = line.split_at_checked(1)?;
            let (left, path) = match sign {
                "-" => (Left::Gone, path),
                "~" => {
                    let (blob, path) = path.split_once(' ')?;
                    (Left::Blob(blob.to_owned()), path)
                }
                _ => (Left::Index, path),
            };
            Some((left, unescape(path)))
        })
        .collect()
}

impl GitCli {
    /// La copia de los cambios: la de `stash create`, con la lista en el mensaje. Va por la entrada estándar, que en
    /// la línea de órdenes una lista larga no cabe.
    pub(super) fn change_copy(
        &self,
        repo: &Path,
        title: &str,
        paths: &[&str],
        gone: &[bool],
        cancel: &AtomicBool,
    ) -> GitResult<String> {
        let listed: Vec<(&str, Left)> = paths
            .iter()
            .zip(gone)
            .map(|(path, gone)| (*path, if *gone { Left::Gone } else { Left::Index }))
            .collect();
        self.commit_copy(repo, title, &listed, cancel)
    }

    /// Guarda una copia de un archivo que va a quedar con el contenido `blob`, para poder recuperarla luego.
    pub(super) fn keep_change(
        &self,
        repo: &Path,
        path: &str,
        blob: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let message = format!("{BACKUP_PREFIX}{path}");
        let listed = [(path, Left::Blob(blob.to_owned()))];
        let copy = self.commit_copy(repo, &message, &listed, cancel)?;
        self.apply(repo, ["stash", "store", "-m", &message, &copy], cancel)
    }

    fn commit_copy(
        &self,
        repo: &Path,
        title: &str,
        paths: &[(&str, Left)],
        cancel: &AtomicBool,
    ) -> GitResult<String> {
        let created = self
            .write(Call::new(repo, ["stash", "create"]).cancel(cancel))?
            .line();
        if !is_commit_sha(&created) {
            return refused(GitProblem::Failed);
        }
        let parts: Vec<String> = ["^{tree}", "^1", "^2"]
            .iter()
            .map(|suffix| format!("{created}{suffix}"))
            .collect();
        let args = [
            "commit-tree",
            &parts[0],
            "-p",
            &parts[1],
            "-p",
            &parts[2],
            "-F",
            "-",
        ];
        let call = Call::new(repo, args).input(message(title, paths).into_bytes());
        let copy = self.write(call.cancel(cancel))?.line();
        if !is_commit_sha(&copy) {
            return refused(GitProblem::Failed);
        }
        Ok(copy)
    }

    /// Si `sha` es una copia de la aplicación, la recupera y contesta `true`.
    pub(super) fn restore_copy(
        &self,
        repo: &Path,
        sha: &str,
        cancel: &AtomicBool,
    ) -> GitResult<bool> {
        let subject = self.read(Call::new(repo, ["stash", "list", "--format=%H %gs"]))?;
        let own = String::from_utf8_lossy(&subject.stdout)
            .lines()
            .filter_map(|line| line.split_once(' '))
            .any(|(each, message)| {
                each == sha
                    && (message.starts_with(BACKUP_PREFIX)
                        || message
                            .split_once(": ")
                            .is_some_and(|(_, rest)| rest.starts_with(BACKUP_PREFIX)))
            });
        if !own {
            return Ok(false);
        }
        let untracked = format!("{sha}^3");
        let index = format!("{sha}^2");
        // La de archivos nuevos los guarda en un tercer padre y no cambia nada de lo seguido.
        let (source, paths, gone) = if self.exists(repo, &untracked)? {
            let args = ["ls-tree", "-r", "-z", "--name-only", &untracked, "--"];
            let tree = self.read(Call::new(repo, args))?;
            let paths: Vec<String> = tree
                .stdout
                .split(|&byte| byte == 0)
                .filter(|path| !path.is_empty())
                .map(|path| String::from_utf8_lossy(path).into_owned())
                .collect();
            // Lo que ya exista no se pisa.
            if paths
                .iter()
                .any(|path| repo.join(path).symlink_metadata().is_ok())
            {
                return refused(GitProblem::DirtyTree);
            }
            (untracked, paths, Vec::new())
        } else {
            let commit = self.read(Call::new(repo, ["cat-file", "commit", sha]))?;
            let list = listed(&String::from_utf8_lossy(&commit.stdout));
            if list.is_empty() {
                return Ok(false);
            }
            let mut as_index = Vec::new();
            for (left, path) in &list {
                match left {
                    Left::Blob(blob) => {
                        let file = format!("./{path}");
                        let is = |args: &[&str]| -> GitResult<bool> {
                            let now = self.look(Call::new(repo, args.iter().copied()))?;
                            Ok(now.ok() && now.line() == *blob)
                        };
                        // Con `autocrlf`, lo guardado con CRLF ya no se convierte igual: también vale tal cual.
                        if !is(&["hash-object", "--", &file])?
                            && !is(&["hash-object", "--no-filters", "--", &file])?
                        {
                            return refused(GitProblem::DirtyTree);
                        }
                    }
                    _ => as_index.push(path.clone()),
                }
            }
            self.nothing_hidden(repo, list.iter().map(|(_, path)| path.as_str()))?;
            if !as_index.is_empty() {
                self.unchanged_since(repo, &index, &as_index)?;
            }
            let (gone, kept): (Vec<_>, Vec<_>) =
                list.into_iter().partition(|(left, _)| *left == Left::Gone);
            let paths =
                |list: Vec<(Left, String)>| list.into_iter().map(|(_, path)| path).collect();
            (sha.to_owned(), paths(kept), paths(gone))
        };
        if !paths.iter().chain(&gone).all(|path| same_shape(repo, path)) {
            return refused(GitProblem::DirtyTree);
        }
        let source = format!("--source={source}");
        let args = ["restore", "--no-recurse-submodules", &source, "--worktree"];
        if !paths.is_empty() {
            let paths = paths.iter().map(String::as_str);
            self.apply_to(repo, args, paths, cancel)?;
        }
        // Siguen como en el índice (comprobado arriba): borrarlos no pierde nada.
        for path in &gone {
            if std::fs::remove_file(repo.join(path)).is_err() {
                return refused(GitProblem::Failed);
            }
        }
        Ok(true)
    }

    /// Que esos archivos sigan como los dejó el descarte (como estaban preparados entonces).
    fn unchanged_since(&self, repo: &Path, index: &str, paths: &[String]) -> GitResult<()> {
        let each = || paths.iter().map(String::as_str);
        let same = self.look(Call::new(repo, ["diff", "--quiet", index]).paths(each()))?;
        if !same.ok() {
            return refused(GitProblem::DirtyTree);
        }
        let args = ["ls-tree", "-r", "-z", "--name-only", index];
        let tree = self.read(Call::new(repo, args).paths(each()))?;
        let there: Vec<&[u8]> = tree.stdout.split(|&byte| byte == 0).collect();
        // Uno que entonces no estaba y ahora sí es de otra cosa.
        let appeared = paths.iter().any(|path| {
            !there.contains(&path.as_bytes()) && repo.join(path).symlink_metadata().is_ok()
        });
        if appeared {
            return refused(GitProblem::DirtyTree);
        }
        Ok(())
    }
}
