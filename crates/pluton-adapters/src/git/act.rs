//! Lo que cambia algo. Cada acción comprueba antes lo que la haría peligrosa y deja a git negarse en lo demás.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use pluton_domain::git::parse::{self, BACKUP_PREFIX, Status};
use pluton_domain::git::{
    Area, ConflictSide, GitAction, GitFailure, GitProblem, GitResult, Operation, ResetMode,
};
use pluton_domain::mask;

use super::guard::{MAX_READ, REVERTED, WRITTEN, Writes, read_small, read_text, same_shape};
use super::read::hunk_id;
use super::{Call, GitCli};
use crate::github::secret_file;

/// Lo preparado que se revisa en busca de credenciales; si no cabe, se avisa.
const MAX_REVIEW: usize = 32 * 1024 * 1024;
const MAX_LISTED: usize = 20;

/// Los *hooks* que pueden parar un commit.
const COMMIT_HOOKS: [&str; 4] = [
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "pre-merge-commit",
];

fn refused<T>(problem: GitProblem) -> GitResult<T> {
    Err(problem.into())
}

/// Solo archivos normales: una tubería o un enlace a un dispositivo no se abren.
fn is_plain(file: &Path) -> bool {
    fs::symlink_metadata(file).is_ok_and(|found| found.is_file())
}

/// Un archivo con las dos marcas de conflicto a principio de línea no está arreglado.
fn has_markers(file: &Path) -> bool {
    if !is_plain(file) {
        return false;
    }
    // Demasiado grande para mirarlo: se toma por sin arreglar.
    let Some(bytes) = read_small(file, MAX_READ) else {
        return true;
    };
    let starts = |mark: &[u8]| {
        bytes
            .split(|&byte| byte == b'\n')
            .any(|line| line.starts_with(mark))
    };
    starts(b"<<<<<<< ") && starts(b">>>>>>> ")
}

/// Un bloque de un parche: dónde empieza en cada lado y sus líneas, con su salto si lo tienen.
struct Hunk<'a> {
    old_start: usize,
    new_start: usize,
    old: Vec<&'a [u8]>,
    new: Vec<&'a [u8]>,
}

/// `-a[,b]`: inicio y recuento.
fn range(text: &str) -> Option<(usize, usize)> {
    let (start, count) = text
        .get(1..)?
        .split_once(',')
        .unwrap_or((text.get(1..)?, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
}

fn read_hunk(bytes: &[u8]) -> Option<Hunk<'_>> {
    let mut lines = bytes.split_inclusive(|&byte| byte == b'\n');
    let head = String::from_utf8_lossy(lines.next()?);
    let mut parts = head.split(' ').skip(1);
    let (old_start, old_count) = range(parts.next()?)?;
    let (new_start, new_count) = range(parts.next()?)?;
    let (mut old, mut new): (Vec<&[u8]>, Vec<&[u8]>) = (Vec::new(), Vec::new());
    let mut last = b' ';
    for line in lines {
        let (&sign, text) = line.split_first()?;
        if sign == b'\\' {
            // «Sin salto al final»: se lo quita a la línea de antes, en el lado que la tenga.
            for (side, has) in [(&mut old, last != b'+'), (&mut new, last != b'-')] {
                if has && let Some(end) = side.last_mut() {
                    *end = end.strip_suffix(b"\n").unwrap_or(end);
                }
            }
            continue;
        }
        last = sign;
        if sign != b'+' {
            old.push(text);
        }
        if sign != b'-' {
            new.push(text);
        }
    }
    (old.len() == old_count && new.len() == new_count).then_some(Hunk {
        old_start,
        new_start,
        old,
        new,
    })
}

/// `content` con `from` cambiado por `to` justo en la línea `start`; `None` si allí no está `from`. Sin buscar en
/// ningún otro sitio: en un archivo con bloques repetidos, buscar acierta en el que no es.
fn replace_at(content: &[u8], start: usize, from: &[&[u8]], to: &[&[u8]]) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = content.split_inclusive(|&byte| byte == b'\n').collect();
    // Sin líneas que quitar, `start` es la línea detrás de la que se pone.
    let at = if from.is_empty() {
        start
    } else {
        start.checked_sub(1)?
    };
    let end = at.checked_add(from.len())?;
    if end > lines.len() || lines.get(at..end)? != from {
        return None;
    }
    let out = [&lines[..at], to, &lines[end..]].concat();
    Some(out.concat())
}

impl GitCli {
    /// `git merge`, sin apartar cambios por su cuenta.
    pub(super) fn merge(&self, repo: &Path, what: &[&str], cancel: &AtomicBool) -> GitResult<()> {
        let mut args = vec![
            "merge",
            "--no-edit",
            "--no-autostash",
            "--no-overwrite-ignore",
            "--cleanup=whitespace",
        ];
        args.extend_from_slice(what);
        self.apply(repo, args, cancel)
            .map_err(|failure| self.hooked_unless_blocked(repo, failure))
    }

    /// Las rutas de un submódulo (modo 160000) entre `paths`.
    fn any_submodule(&self, repo: &Path, paths: &[String]) -> GitResult<bool> {
        let paths = paths.iter().map(String::as_str);
        let listed = self.read(Call::new(repo, ["ls-files", "-s", "-z"]).paths(paths))?;
        Ok(listed
            .stdout
            .split(|&byte| byte == 0)
            .any(|record| record.starts_with(b"160000 ")))
    }

    /// Guarda el contenido de un archivo en los objetos de git, por si hiciera falta. No falla: es un extra.
    fn keep_blob(&self, repo: &Path, path: &str) {
        if is_plain(&repo.join(path)) {
            let file = format!("./{path}");
            let args = ["hash-object", "-w", "--no-filters", "--", &file];
            self.write(Call::new(repo, args)).ok();
        }
    }

    pub(super) fn full_status(&self, repo: &Path) -> GitResult<Status> {
        let config = self.config(repo)?;
        let output = self.read(
            Call::new(
                repo,
                [
                    "status",
                    "--porcelain=v2",
                    "-z",
                    "--branch",
                    "--untracked-files=all",
                    "--ignore-submodules=dirty",
                    "--renames",
                ],
            )
            .with(&config.neutral),
        )?;
        Ok(parse::status(&output.stdout, usize::MAX))
    }

    /// Cambiar sin más, y sin cortarlo a medias.
    pub(super) fn apply<'a>(
        &self,
        repo: &Path,
        args: impl IntoIterator<Item = &'a str>,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        self.whole(Call::new(repo, args), cancel).map(drop)
    }

    /// Lo mismo con rutas.
    pub(super) fn apply_to<'a>(
        &self,
        repo: &Path,
        args: impl IntoIterator<Item = &'a str>,
        paths: impl IntoIterator<Item = &'a str>,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        self.whole(Call::new(repo, args).paths(paths), cancel)
            .map(drop)
    }

    /// Si falló y hay un *hook* que pudo pararlo, fue él.
    pub(super) fn hooked(
        &self,
        repo: &Path,
        names: &[&str],
        mut failure: GitFailure,
    ) -> GitFailure {
        use GitProblem as Problem;
        if matches!(
            failure.problem,
            Problem::Locked
                | Problem::NoAuthor
                | Problem::SigningFailed
                | Problem::AuthFailed
                | Problem::Network
                | Problem::RemoteAhead
                | Problem::Rejected
                | Problem::Cancelled
                | Problem::TimedOut
        ) {
            return failure;
        }
        // En modo de escritura: al leer se anulan los *hooks*. Responde con `core.hooksPath` o la carpeta normal.
        let args = ["rev-parse", "--git-path", "hooks"];
        let Ok(folder) = self.write(Call::new(repo, args)) else {
            return failure;
        };
        let hooks = repo.join(folder.line());
        let runnable = |name: &&str| {
            fs::metadata(hooks.join(name))
                .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
        };
        if names.iter().any(runnable) {
            failure.problem = Problem::HookFailed;
        }
        failure
    }

    /// Lo preparado que parece llevar credenciales: por el nombre del archivo o por una clave reconocible.
    fn secrets_staged(&self, repo: &Path) -> GitResult<Vec<String>> {
        let diff = |extra: &[&'static str]| {
            let mut args = vec![
                "diff",
                "--cached",
                "--no-renames",
                "--diff-filter=ACMT",
                "--no-ext-diff",
                "--no-textconv",
                // También lo marcado como binario (`-diff`, UTF-16).
                "--text",
                "--ignore-submodules=dirty",
            ];
            args.extend_from_slice(extra);
            args.push("--");
            self.read(Call::new(repo, args).cap(MAX_REVIEW))
        };
        let names = diff(&["--name-only", "-z"])?;
        let patches = diff(&["-p", "-U0", "--submodule=short"])?;
        let names: Vec<String> = names
            .stdout
            .split(|&byte| byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect();
        let mut found: BTreeSet<&str> = names
            .iter()
            .filter(|name| secret_file(name))
            .map(String::as_str)
            .collect();
        let sections = parse::files(&patches.stdout);
        // Un trozo por archivo y en el mismo orden; un cambio de tipo trae dos.
        let mut sections = sections.into_iter().peekable();
        for name in &names {
            let Some(section) = sections.next() else {
                break;
            };
            let mut parts = vec![section];
            let type_change = parse::patch(section)
                .header
                .windows(19)
                .any(|window| window == b"\ndeleted file mode ");
            if type_change {
                parts.extend(sections.next());
            }
            let leaks = parts.iter().any(|part| {
                parse::added(&parse::patch(part)).any(|line| {
                    // Sin los ceros, lo escrito en UTF-16 se reconoce igual.
                    let plain: Vec<u8> = line.iter().copied().filter(|&byte| byte != 0).collect();
                    mask::known_credential(&String::from_utf8_lossy(&plain))
                })
            });
            if leaks {
                found.insert(name);
            }
        }
        let mut found: Vec<String> = found.into_iter().map(mask::path).collect();
        if patches.truncated {
            // No se ha podido revisar entero: se avisa en vez de darlo por bueno.
            found.push("…".to_owned());
        }
        Ok(found)
    }

    fn commit_changes(
        &self,
        repo: &Path,
        message: &str,
        amend: bool,
        allow_secrets: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let status = self.full_status(repo)?;
        if !status.conflicts.is_empty() {
            return refused(GitProblem::Conflicts);
        }
        // Corregir a medias de una mezcla o de recolocar cambiaría el commit que no es.
        if amend && Self::operation(repo).is_some() {
            return refused(GitProblem::NotPossible);
        }
        if amend && status.head.is_none() {
            return refused(GitProblem::NothingToCommit);
        }
        if !amend && status.staged.is_empty() && Self::operation(repo).is_none() {
            return refused(GitProblem::NothingToCommit);
        }
        if !allow_secrets {
            let mut found = self.secrets_staged(repo)?;
            if !found.is_empty() {
                found.truncate(MAX_LISTED);
                return Err(GitFailure {
                    problem: GitProblem::Secrets,
                    output: Some(found.join("\n")),
                });
            }
        }
        let mut args = vec!["commit"];
        if amend {
            args.push("--amend");
        }
        let keep = message.trim().is_empty();
        args.extend_from_slice(if keep {
            &["--no-edit"]
        } else {
            &["--cleanup=whitespace", "-F", "-"]
        });
        let mut call = Call::new(repo, args).cancel(cancel);
        if !keep {
            call = call.input(message.as_bytes().to_vec());
        }
        self.write(call)
            .map(drop)
            .map_err(|failure| self.hooked(repo, &COMMIT_HOOKS, failure))
    }

    fn undo_commit(&self, repo: &Path, cancel: &AtomicBool) -> GitResult<()> {
        if Self::operation(repo).is_some() {
            return refused(if self.full_status(repo)?.conflicts.is_empty() {
                GitProblem::Invalid
            } else {
                GitProblem::Conflicts
            });
        }
        if self.head(repo)?.is_none() {
            return refused(GitProblem::NothingToCommit);
        }
        // Del propio commit: en un clon superficial `HEAD^` no está, pero el padre existe.
        let commit = self.read(Call::new(repo, ["cat-file", "commit", "HEAD"]))?;
        let parents: Vec<String> = String::from_utf8_lossy(&commit.stdout)
            .lines()
            .take_while(|line| !line.is_empty())
            .filter_map(|line| line.strip_prefix("parent ").map(str::to_owned))
            .collect();
        match parents.as_slice() {
            [parent] => {
                if !self.exists(repo, parent)? {
                    return refused(GitProblem::NotPossible);
                }
                let args = ["reset", "-q", "--soft", "--no-recurse-submodules", parent];
                self.apply(repo, args, cancel)
            }
            // El primero: la rama vuelve a no tener ninguno y todo queda preparado.
            [] if self.current_branch(repo)?.is_some() => {
                self.apply(repo, ["update-ref", "-d", "HEAD"], cancel)
            }
            // Sin rama, borraría `HEAD` y dejaría el repositorio roto.
            [] => refused(GitProblem::Invalid),
            // Deshacer una mezcla dejaría lo de la otra rama como si fuera propio.
            _ => refused(GitProblem::NotPossible),
        }
    }

    /// Copia primero y descarta después; si la copia falla, no se toca nada.
    fn discard(&self, repo: &Path, paths: &[String], cancel: &AtomicBool) -> GitResult<()> {
        let status = self.full_status(repo)?;
        let mut tracked = Vec::new();
        let mut untracked = Vec::new();
        // Con un `git add -N` de por medio git no puede guardar ninguna copia.
        if status
            .unstaged
            .iter()
            .any(|file| file.status == pluton_domain::git::FileState::Added)
        {
            return Err(GitFailure {
                problem: GitProblem::NotPossible,
                output: Some(
                    "Hay archivos marcados con «git add -N»: prepáralos o quítales la marca antes de descartar."
                        .to_owned(),
                ),
            });
        }
        if self.any_submodule(repo, paths)? {
            return refused(GitProblem::NotPossible);
        }
        for path in paths {
            if path.ends_with('/') {
                return refused(GitProblem::Invalid);
            }
            if status.conflicts.iter().any(|file| &file.path == path) {
                return refused(GitProblem::Conflicts);
            }
            // Un archivo que ahora es carpeta, o al revés: recuperarlo borraría lo que hay.
            if !same_shape(repo, path) {
                return refused(GitProblem::DirtyTree);
            }
            match status.unstaged.iter().find(|file| &file.path == path) {
                Some(file) if file.status == pluton_domain::git::FileState::Untracked => {
                    // Ocupa el nombre de un borrado o de un renombrado preparado: la copia los mezclaría.
                    let shared = status.staged.iter().any(|file| {
                        file.previous_path.as_ref() == Some(path)
                            || (&file.path == path
                                && file.status == pluton_domain::git::FileState::Deleted)
                    });
                    if shared {
                        return refused(GitProblem::NotPossible);
                    }
                    untracked.push(path.as_str());
                }
                Some(_) => tracked.push(path.as_str()),
                None => return refused(GitProblem::Changed),
            }
        }
        let others = paths.len() - 1;
        let message = if others == 0 {
            format!("{BACKUP_PREFIX}{}", paths[0])
        } else {
            format!("{BACKUP_PREFIX}{} (+{others})", paths[0])
        };
        if !tracked.is_empty() {
            let gone: Vec<bool> = tracked
                .iter()
                .map(|path| fs::symlink_metadata(repo.join(path)).is_err())
                .collect();
            let copy = self.change_copy(repo, &message, &tracked, &gone, cancel)?;
            self.apply(repo, ["stash", "store", "-m", &message, &copy], cancel)?;
        }
        if !untracked.is_empty() {
            self.apply_to(
                repo,
                ["stash", "push", "--include-untracked", "-m", &message],
                untracked,
                cancel,
            )?;
        }
        if !tracked.is_empty() {
            let args = ["restore", "--no-recurse-submodules", "--worktree"];
            self.apply_to(repo, args, tracked, cancel)?;
        }
        Ok(())
    }

    fn stage(&self, repo: &Path, paths: &[String], cancel: &AtomicBool) -> GitResult<()> {
        let status = self.full_status(repo)?;
        let unresolved = |path: &String| {
            status.conflicts.iter().any(|file| &file.path == path) && has_markers(&repo.join(path))
        };
        if paths.iter().any(unresolved) {
            return refused(GitProblem::Conflicts);
        }
        let paths = paths.iter().map(String::as_str);
        self.apply_to(repo, ["add", "-A"], paths, cancel)
    }

    fn unstage(&self, repo: &Path, paths: &[String], cancel: &AtomicBool) -> GitResult<()> {
        let status = self.full_status(repo)?;
        if !status.conflicts.is_empty() {
            return refused(GitProblem::Conflicts);
        }
        let mut all: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
        // Un renombrado son dos rutas.
        for file in &status.staged {
            if all.contains(file.path.as_str())
                && let Some(previous) = &file.previous_path
            {
                all.insert(previous);
            }
        }
        Self::keeps_staged_copies(repo, &status, |path| all.contains(path))?;
        if status.head.is_some() {
            self.apply_to(repo, ["reset", "-q"], all, cancel)
        } else {
            self.apply_to(repo, ["rm", "--cached", "-q", "-r", "-f"], all, cancel)
        }
    }

    /// Si lo preparado es la única copia (el archivo ya no está en el disco), quitarlo lo perdería.
    fn keeps_staged_copies(
        repo: &Path,
        status: &Status,
        chosen: impl Fn(&str) -> bool,
    ) -> GitResult<()> {
        let only_copy = status.staged.iter().any(|file| {
            chosen(&file.path)
                && file.status != pluton_domain::git::FileState::Deleted
                && fs::symlink_metadata(repo.join(&file.path)).is_err()
        });
        if only_copy {
            return refused(GitProblem::DirtyTree);
        }
        Ok(())
    }

    fn unstage_all(&self, repo: &Path, cancel: &AtomicBool) -> GitResult<()> {
        let status = self.full_status(repo)?;
        if !status.conflicts.is_empty() {
            return refused(GitProblem::Conflicts);
        }
        // Sin lo de la otra rama preparado, la mezcla acabaría en un commit que lo descarta.
        if Self::operation(repo) == Some(Operation::Merge) {
            return refused(GitProblem::NotPossible);
        }
        Self::keeps_staged_copies(repo, &status, |_| true)?;
        // Con `.`: un `reset` sin rutas olvidaría lo que esté a medias.
        if status.head.is_some() {
            self.apply(repo, ["reset", "-q", "--", "."], cancel)
        } else {
            let args = [
                "rm",
                "--cached",
                "-q",
                "-r",
                "-f",
                "--ignore-unmatch",
                "--",
                ".",
            ];
            self.apply(repo, args, cancel)
        }
    }

    fn stage_hunk(
        &self,
        repo: &Path,
        path: &str,
        wanted: &str,
        area: Area,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let config = self.config(repo)?;
        if area == Area::Unstaged && self.locally_filtered(repo, &config, path)? {
            return refused(GitProblem::NotPossible);
        }
        let file = self.listed(repo, &config, area, path)?;
        let raw = self.raw_diff(repo, &config, area, &file)?;
        let Some(section) = parse::files(&raw.bytes).into_iter().next() else {
            return refused(GitProblem::Changed);
        };
        let parsed = parse::patch(section);
        let Some(hunk) = parsed
            .hunks
            .iter()
            .find(|hunk| hunk_id(path, area, hunk) == wanted)
        else {
            return refused(GitProblem::Changed);
        };
        let read = read_hunk(hunk).ok_or(GitProblem::Changed)?;
        // El contenido preparado se construye aquí, en el sitio exacto, con los bytes de git (no el texto tapado).
        let entry = format!(":0:{path}");
        let current = self.read(Call::new(repo, ["cat-file", "blob", &entry]))?;
        let content = if area == Area::Staged {
            replace_at(&current.stdout, read.new_start, &read.new, &read.old)
        } else {
            replace_at(&current.stdout, read.old_start, &read.old, &read.new)
        };
        let content = content
            .filter(|_| !current.truncated)
            .ok_or(GitProblem::Changed)?;
        let listed = self.read(Call::new(repo, ["ls-files", "-s", "-z"]).paths([path]))?;
        let mode = String::from_utf8_lossy(&listed.stdout)
            .split(' ')
            .next()
            .filter(|mode| matches!(*mode, "100644" | "100755"))
            .map(str::to_owned)
            .ok_or(GitProblem::Changed)?;
        let args = ["hash-object", "-w", "--stdin", "--no-filters"];
        let blob = self
            .write(Call::new(repo, args).input(content).cancel(cancel))?
            .line();
        let info = format!("{mode},{blob},{path}");
        self.apply(repo, ["update-index", "--cacheinfo", &info], cancel)
    }

    /// La rama local o del remoto con ese nombre.
    fn branch_ref(&self, repo: &Path, name: &str) -> GitResult<String> {
        for prefix in ["refs/heads/", "refs/remotes/"] {
            let full = format!("{prefix}{name}");
            if self.exists(repo, &full)? {
                return Ok(full);
            }
        }
        refused(GitProblem::Changed)
    }

    fn commit_exists(&self, repo: &Path, sha: &str) -> GitResult<()> {
        if self.exists(repo, sha)? {
            Ok(())
        } else {
            refused(GitProblem::Changed)
        }
    }

    fn create_branch(
        &self,
        repo: &Path,
        name: &str,
        from: Option<&str>,
        switch: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        if self.exists(repo, &format!("refs/heads/{name}"))? {
            return refused(GitProblem::BranchExists);
        }
        let start = match from {
            Some(from) if pluton_domain::commit::is_commit_sha(from) => {
                self.commit_exists(repo, from)?;
                Some(from.to_owned())
            }
            Some(from) => Some(match self.branch_ref(repo, from) {
                Ok(full) => full,
                Err(_) if self.exists(repo, &format!("refs/tags/{from}"))? => {
                    format!("refs/tags/{from}")
                }
                Err(failure) => return Err(failure),
            }),
            None => None,
        };
        if switch && let Some(start) = &start {
            self.keep_ignored_from(repo, start)?;
        }
        let mut args = if switch {
            vec![
                "switch",
                "--no-recurse-submodules",
                "--no-overwrite-ignore",
                "--no-track",
                "-c",
                name,
            ]
        } else {
            vec!["branch", "--no-track", name]
        };
        args.extend(start.as_deref());
        self.apply(repo, args, cancel)
    }

    fn track_branch(&self, repo: &Path, remote_branch: &str, cancel: &AtomicBool) -> GitResult<()> {
        let full = format!("refs/remotes/{remote_branch}");
        self.commit_exists(repo, &full)?;
        let remotes = self.config(repo)?.remotes();
        let name = remotes
            .iter()
            .filter_map(|remote| {
                remote_branch
                    .strip_prefix(remote.as_str())?
                    .strip_prefix('/')
            })
            .min_by_key(|name| name.len())
            .ok_or(GitProblem::Changed)?;
        if self.exists(repo, &format!("refs/heads/{name}"))? {
            return refused(GitProblem::BranchExists);
        }
        self.keep_ignored_from(repo, &full)?;
        let args = [
            "switch",
            "--no-recurse-submodules",
            "--no-overwrite-ignore",
            "--track",
            "-c",
            name,
            &full,
        ];
        self.apply(repo, args, cancel)
    }

    fn resolve(
        &self,
        repo: &Path,
        path: &str,
        side: ConflictSide,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let unmerged = self.read(Call::new(repo, ["ls-files", "-u", "-z"]).paths([path]))?;
        if unmerged
            .stdout
            .split(|&byte| byte == 0)
            .any(|record| record.starts_with(b"160000 "))
        {
            return refused(GitProblem::NotPossible);
        }
        // `modo sha etapa\truta`: 2 es lo de la rama y 3 lo que llega.
        let stages: Vec<u8> = unmerged
            .stdout
            .split(|&byte| byte == 0)
            .filter_map(|record| {
                let tab = record.iter().position(|&byte| byte == b'\t')?;
                (&record[tab + 1..] == path.as_bytes()).then(|| record[tab - 1])
            })
            .collect();
        if stages.is_empty() {
            return refused(GitProblem::Changed);
        }
        // Al recolocar, git llama «nuestro» a la base y «suyo» a los commits propios.
        let rebasing = Self::operation(repo) == Some(Operation::Rebase);
        let chosen = match side {
            ConflictSide::AsIs => None,
            ConflictSide::Current => Some(if rebasing { b'3' } else { b'2' }),
            ConflictSide::Incoming => Some(if rebasing { b'2' } else { b'3' }),
        };
        if chosen.is_some() {
            // Elegir un lado sobrescribe lo arreglado a mano: queda guardado en los objetos.
            self.keep_blob(repo, path);
        }
        match chosen {
            None if has_markers(&repo.join(path)) => return refused(GitProblem::Conflicts),
            None => {}
            // Ese lado lo borró.
            Some(stage) if !stages.contains(&stage) => {
                return self.apply_to(repo, ["rm", "-q", "-f"], [path], cancel);
            }
            Some(stage) => {
                let which = if stage == b'2' { "--ours" } else { "--theirs" };
                self.apply_to(repo, ["checkout", which], [path], cancel)?;
            }
        }
        self.apply_to(repo, ["add", "-A"], [path], cancel)
    }

    /// Los commits que quedan por aplicar de lo que está a medias.
    fn pending(repo: &Path) -> Vec<String> {
        let Some(dir) = Self::git_dir(repo) else {
            return Vec::new();
        };
        let text = |name: &str| read_text(&dir.join(name), MAX_READ);
        let todo = text("rebase-merge/git-rebase-todo") + "\n" + &text("sequencer/todo");
        todo.lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .filter(|word| word.len() >= 7 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .map(str::to_owned)
            .collect()
    }

    /// Adónde se vuelve al dejar lo que está a medias.
    fn origin(repo: &Path) -> Option<String> {
        let dir = Self::git_dir(repo)?;
        [
            "rebase-merge/orig-head",
            "rebase-apply/orig-head",
            "sequencer/head",
        ]
        .iter()
        .map(|name| read_text(&dir.join(name), 4096).trim().to_owned())
        .find(|sha| pluton_domain::commit::is_commit_sha(sha))
    }

    /// Seguir o dejar lo que está a medias.
    fn operate(&self, repo: &Path, proceeding: bool, cancel: &AtomicBool) -> GitResult<()> {
        let operation = Self::operation(repo).ok_or(GitProblem::Changed)?;
        let command = match operation {
            Operation::Merge => "merge",
            Operation::Rebase => "rebase",
            Operation::CherryPick => "cherry-pick",
            Operation::Revert => "revert",
        };
        if !proceeding {
            if operation == Operation::Rebase {
                // `rebase --abort` tira lo editado mientras estaba a medias.
                let status = self.full_status(repo)?;
                let edited = status
                    .unstaged
                    .iter()
                    .any(|file| file.status != pluton_domain::git::FileState::Untracked);
                if edited {
                    return refused(GitProblem::DirtyTree);
                }
                for file in &status.conflicts {
                    self.keep_blob(repo, &file.path);
                }
            }
            if let Some(origin) = Self::origin(repo) {
                self.keep_ignored_from(repo, &origin)?;
            }
            self.apply(repo, [command, "--abort"], cancel)?;
            Self::forget_start(repo);
            return Ok(());
        }
        if !self.full_status(repo)?.conflicts.is_empty() {
            return refused(GitProblem::Conflicts);
        }
        if Self::broken(repo) {
            return refused(GitProblem::NotPossible);
        }
        let pending = Self::pending(repo);
        let filter = if operation == Operation::Revert {
            REVERTED
        } else {
            WRITTEN
        };
        let mut writes = Writes::default();
        self.touched_by(repo, &pending, false, filter, &mut writes)?;
        self.keep_ignored(repo, &writes)?;
        Self::resuming(repo, || {
            self.apply(repo, [command, "--continue"], cancel)
                .or_else(|failure| {
                    if operation != Operation::Merge
                        && Self::says_empty(&failure)
                        && self.is_empty_step(repo)?
                    {
                        // Ya estaba aplicado: se salta, sin nada que perder.
                        self.apply(repo, [command, "--skip"], cancel)
                    } else {
                        Err(self.hooked(repo, &COMMIT_HOOKS, failure))
                    }
                })
        })
    }

    /// Git dice que el paso se ha quedado sin nada que guardar; con cualquier otro fallo no se salta nada.
    fn says_empty(failure: &GitFailure) -> bool {
        matches!(
            failure.problem,
            GitProblem::Failed | GitProblem::NothingToCommit
        ) && failure
            .output
            .as_deref()
            .is_some_and(|text| text.contains("is now empty") || text.contains("nothing to commit"))
    }

    /// El paso a medias no cambia nada ni hay nada editado.
    fn is_empty_step(&self, repo: &Path) -> GitResult<bool> {
        let status = self.full_status(repo)?;
        Ok(status.staged.is_empty()
            && status.conflicts.is_empty()
            && status
                .unstaged
                .iter()
                .all(|file| file.status == pluton_domain::git::FileState::Untracked))
    }

    /// `stash@{n}` de un sha; los números cambian, por eso se busca con el turno tomado.
    fn stash_entry(&self, repo: &Path, sha: &str) -> GitResult<String> {
        let list = self.read(Call::new(repo, ["stash", "list", "--format=%H"]))?;
        String::from_utf8_lossy(&list.stdout)
            .lines()
            .position(|line| line == sha)
            .map(|index| format!("stash@{{{index}}}"))
            .ok_or_else(|| GitProblem::Changed.into())
    }

    fn stash_save(
        &self,
        repo: &Path,
        message: &str,
        untracked: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let mut args = vec!["stash", "push"];
        if untracked {
            args.push("--include-untracked");
        }
        // Ese prefijo es el de las copias de la aplicación.
        if message.trim_start().starts_with(BACKUP_PREFIX.trim_end()) {
            return refused(GitProblem::Invalid);
        }
        if !message.trim().is_empty() {
            args.extend_from_slice(&["-m", message]);
        }
        let done = self.whole(Call::new(repo, args), cancel)?;
        if done.line().starts_with("No local changes") {
            return refused(GitProblem::NothingToCommit);
        }
        Ok(())
    }

    fn stash_apply(
        &self,
        repo: &Path,
        sha: &str,
        remove: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let entry = self.stash_entry(repo, sha)?;
        if !self.restore_copy(repo, sha, cancel)? {
            let mut writes = Writes::default();
            let untracked = format!("{sha}^3");
            let mut parts = vec![sha.to_owned()];
            if self.exists(repo, &untracked)? {
                parts.push(untracked);
            }
            self.touched_by(repo, &parts, false, WRITTEN, &mut writes)?;
            self.keep_ignored(repo, &writes)?;
            // Si se va a borrar, también tiene que volver lo que estaba preparado; si no puede, no se borra.
            let mut args = vec!["stash", "apply"];
            if remove {
                args.push("--index");
            }
            args.push(&entry);
            self.apply(repo, args, cancel)?;
        }
        // Solo si volvió entera. El número se busca otra vez: mientras, ha podido cambiar.
        if remove {
            let entry = self.stash_entry(repo, sha)?;
            self.apply(repo, ["stash", "drop", "-q", &entry], cancel)?;
        }
        Ok(())
    }

    fn create_tag(
        &self,
        repo: &Path,
        name: &str,
        sha: &str,
        message: Option<&str>,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        self.commit_exists(repo, sha)?;
        let Some(message) = message else {
            return self.apply(repo, ["tag", name, sha], cancel);
        };
        let args = ["tag", "-a", "--cleanup=whitespace", "-F", "-", name, sha];
        let call = Call::new(repo, args)
            .input(message.as_bytes().to_vec())
            .cancel(cancel);
        self.write(call).map(drop)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "una rama por acción, sin lógica propia"
    )]
    pub(super) fn perform(
        &self,
        repo: &Path,
        action: &GitAction,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        match action {
            GitAction::Stage { paths } => self.stage(repo, paths, cancel),
            GitAction::StageAll => {
                if self.full_status(repo)?.conflicts.is_empty() {
                    self.apply(repo, ["add", "-A"], cancel)
                } else {
                    refused(GitProblem::Conflicts)
                }
            }
            GitAction::Unstage { paths } => self.unstage(repo, paths, cancel),
            GitAction::UnstageAll => self.unstage_all(repo, cancel),
            GitAction::StageHunk { path, hunk } => {
                self.stage_hunk(repo, path, hunk, Area::Unstaged, cancel)
            }
            GitAction::UnstageHunk { path, hunk } => {
                self.stage_hunk(repo, path, hunk, Area::Staged, cancel)
            }
            GitAction::Discard { paths } => self.discard(repo, paths, cancel),
            GitAction::Commit {
                message,
                amend,
                allow_secrets,
            } => self.commit_changes(repo, message, *amend, *allow_secrets, cancel),
            GitAction::UndoCommit => self.undo_commit(repo, cancel),
            GitAction::CreateBranch { name, from, switch } => {
                self.create_branch(repo, name, from.as_deref(), *switch, cancel)
            }
            GitAction::SwitchBranch { name } => {
                let full = format!("refs/heads/{name}");
                self.commit_exists(repo, &full)?;
                self.keep_ignored_from(repo, &full)?;
                let args = [
                    "switch",
                    "--no-recurse-submodules",
                    "--no-overwrite-ignore",
                    "--no-guess",
                    name,
                ];
                self.apply(repo, args, cancel)
            }
            GitAction::TrackBranch { remote_branch } => {
                self.track_branch(repo, remote_branch, cancel)
            }
            GitAction::RenameBranch { name, new_name } => {
                self.apply(repo, ["branch", "-m", name, new_name], cancel)
            }
            GitAction::DeleteBranch { name, force } => {
                if self.current_branch(repo)?.as_ref() == Some(name) {
                    return refused(GitProblem::Invalid);
                }
                let flag = if *force { "-D" } else { "-d" };
                self.apply(repo, ["branch", flag, name], cancel)
            }
            GitAction::Merge { branch } => {
                Self::nothing_going_on(repo)?;
                let full = self.branch_ref(repo, branch)?;
                self.keep_ignored_merging(repo, &full)?;
                // Con la referencia entera git la nombraría así en el mensaje.
                let kind = if full.starts_with("refs/heads/") {
                    "branch"
                } else {
                    "remote-tracking branch"
                };
                let message = format!("Merge {kind} '{branch}'");
                self.merge(repo, &["-m", &message, &full], cancel)
            }
            GitAction::Rebase { onto } => {
                Self::nothing_going_on(repo)?;
                let full = self.branch_ref(repo, onto)?;
                self.keep_ignored_rebasing(repo, &full)?;
                let args = ["rebase", "--no-autostash", &full];
                self.starting(repo, || self.apply(repo, args, cancel))
            }
            GitAction::CherryPick { sha } => {
                Self::nothing_going_on(repo)?;
                self.commit_exists(repo, sha)?;
                let mut writes = Writes::default();
                let one = std::slice::from_ref(sha);
                self.touched_by(repo, one, false, WRITTEN, &mut writes)?;
                self.keep_ignored(repo, &writes)?;
                self.apply(repo, ["cherry-pick", sha], cancel)
            }
            GitAction::Revert { sha } => {
                Self::nothing_going_on(repo)?;
                self.commit_exists(repo, sha)?;
                let mut writes = Writes::default();
                let one = std::slice::from_ref(sha);
                self.touched_by(repo, one, false, REVERTED, &mut writes)?;
                self.keep_ignored(repo, &writes)?;
                self.apply(repo, ["revert", "--no-edit", sha], cancel)
            }
            GitAction::ResetTo { sha, mode } => {
                if Self::operation(repo).is_some() {
                    return refused(GitProblem::Invalid);
                }
                self.commit_exists(repo, sha)?;
                let mode = match mode {
                    ResetMode::Soft => "--soft",
                    ResetMode::Mixed => "--mixed",
                };
                let args = ["reset", "-q", "--no-recurse-submodules", mode, sha];
                self.apply(repo, args, cancel)
            }
            GitAction::ResolveConflict { path, side } => self.resolve(repo, path, *side, cancel),
            GitAction::ContinueOperation => self.operate(repo, true, cancel),
            GitAction::AbortOperation => self.operate(repo, false, cancel),
            GitAction::Fetch { any_key } => self.fetch(repo, *any_key, cancel),
            GitAction::Pull { mode, any_key } => self.pull(repo, *mode, *any_key, cancel),
            GitAction::Push { replace, any_key } => self.push(repo, *replace, *any_key, cancel),
            GitAction::StashSave { message, untracked } => {
                self.stash_save(repo, message, *untracked, cancel)
            }
            GitAction::StashApply { sha, remove } => self.stash_apply(repo, sha, *remove, cancel),
            GitAction::StashDrop { sha } => {
                let entry = self.stash_entry(repo, sha)?;
                self.apply(repo, ["stash", "drop", "-q", &entry], cancel)
            }
            GitAction::CreateTag { name, sha, message } => {
                self.create_tag(repo, name, sha, message.as_deref(), cancel)
            }
            GitAction::DeleteTag { name } => self.apply(repo, ["tag", "-d", name], cancel),
            GitAction::PushTag { name, any_key } => self.push_tag(repo, name, *any_key, cancel),
        }
    }

    /// En una mezcla, conflictos o cambios sin guardar no son cosa del *hook*.
    fn hooked_unless_blocked(&self, repo: &Path, failure: GitFailure) -> GitFailure {
        if matches!(
            failure.problem,
            GitProblem::Conflicts | GitProblem::DirtyTree
        ) {
            failure
        } else {
            self.hooked(repo, &COMMIT_HOOKS, failure)
        }
    }
}
