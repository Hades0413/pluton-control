//! Comprobaciones antes de actuar: lo que git pisaría sin avisar (lo ignorado) y lo que en el disco no es lo que
//! parece. Aquí van también las lecturas directas de archivos: solo de archivos normales y con tope.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use pluton_domain::git::{GitFailure, GitProblem, GitResult};
use pluton_domain::mask;

use super::{Call, GitCli};

/// Archivos ignorados que se nombran como mucho.
const MAX_LISTED: usize = 100;
/// Bytes de rutas en una sola orden.
const BATCH: usize = 64 * 1024;
/// De un archivo que se lee aquí.
pub(super) const MAX_READ: u64 = 8 * 1024 * 1024;

/// El contenido de un archivo normal (siguiendo enlaces) sin pasar del tope. Una tubería o un dispositivo no se abren:
/// la lectura no acabaría.
pub(super) fn read_small(path: &Path, max: u64) -> Option<Vec<u8>> {
    if !fs::metadata(path).is_ok_and(|found| found.is_file() && found.len() <= max) {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(max)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// Escribe un archivo de una vez (temporal al lado y renombrado), con los permisos que tenía o `new_mode`. Un enlace simbólico se
/// sustituiría, no se seguiría: quien llama lo rechaza antes.
/// `before` es lo que se leyó: si otro programa ha guardado mientras, no se pisa.
pub(super) fn write_whole(
    target: &Path,
    before: Option<&[u8]>,
    content: &[u8],
    new_mode: u32,
) -> GitResult<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = target.parent().ok_or(GitProblem::Failed)?;
    let temporary = folder.join(format!(
        ".pluton-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(content)?;
        let permissions = fs::symlink_metadata(target).map_or_else(
            |_| Permissions::from_mode(new_mode),
            |found| found.permissions(),
        );
        file.set_permissions(permissions)?;
        file.sync_all()
    })();
    let done = if written.is_err() {
        Err(GitProblem::Failed)
    } else if read_small(target, MAX_READ).as_deref() != before {
        Err(GitProblem::Changed)
    } else {
        fs::rename(&temporary, target).map_err(|_| GitProblem::Failed)
    };
    done.map_err(|problem| {
        fs::remove_file(&temporary).ok();
        problem.into()
    })
}

/// Si la ruta sigue siendo un archivo (o nada) y sus carpetas, carpetas de verdad. Si no, git borraría lo que hay.
pub(super) fn same_shape(repo: &Path, path: &str) -> bool {
    let file = repo.join(path);
    if fs::symlink_metadata(&file).is_ok_and(|found| found.is_dir()) {
        return false;
    }
    file.ancestors()
        .skip(1)
        .take_while(|folder| *folder != repo)
        .all(|folder| fs::symlink_metadata(folder).map_or(true, |found| found.is_dir()))
}

/// Lo que hay en el disco donde se escribiría `path`: el propio archivo, o el que ocupa el sitio de una carpeta.
fn in_the_way(repo: &Path, path: &OsStr) -> Option<OsString> {
    let mut walked = PathBuf::new();
    let mut parts = Path::new(path).components().peekable();
    while let Some(part) = parts.next() {
        walked.push(part);
        let found = fs::symlink_metadata(repo.join(&walked)).ok()?;
        if parts.peek().is_none() || !found.is_dir() {
            return Some(walked.into_os_string());
        }
    }
    None
}

/// Nombres separados por NUL; `log` pone además saltos entre commits.
fn names(output: &[u8]) -> impl Iterator<Item = OsString> {
    output.split(|&byte| byte == 0).filter_map(|name| {
        let start = name.iter().position(|&byte| byte != b'\n')?;
        Some(OsString::from_vec(name[start..].to_vec()))
    })
}

/// El mismo, como texto y vacío si no se puede leer.
pub(super) fn read_text(path: &Path, max: u64) -> String {
    let bytes = read_small(path, max).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Lo que un commit escribe al aplicarlo (todo menos lo que borra) y al revertirlo (menos lo que añadió).
pub(super) const WRITTEN: &str = "--diff-filter=d";
pub(super) const REVERTED: &str = "--diff-filter=a";

/// Lo que una operación va a escribir.
#[derive(Default)]
pub(super) struct Writes {
    paths: BTreeSet<OsString>,
}

impl Writes {
    pub(super) fn add(&mut self, path: &str) {
        self.paths.insert(path.into());
    }
}

impl GitCli {
    fn gather(&self, repo: &Path, args: &[&str], writes: &mut Writes) -> GitResult<()> {
        let output = self.read(Call::new(repo, args))?;
        // Sin la lista entera no se puede asegurar nada.
        if output.truncated {
            return Err(GitProblem::NotPossible.into());
        }
        writes.paths.extend(names(&output.stdout));
        Ok(())
    }

    /// Los archivos que `target` tiene y `HEAD` no.
    pub(super) fn added_by(&self, repo: &Path, target: &str, writes: &mut Writes) -> GitResult<()> {
        if self.head(repo)?.is_none() {
            let args = ["ls-tree", "-r", "-z", "--name-only", target, "--"];
            return self.gather(repo, &args, writes);
        }
        let args = [
            "diff",
            "--no-renames",
            "--no-ext-diff",
            "--diff-filter=A",
            "--name-only",
            "-z",
            "HEAD",
            target,
            "--",
        ];
        self.gather(repo, &args, writes)
    }

    /// Todo lo que tocan los commits que se vuelven a aplicar (un rango o una lista suelta).
    pub(super) fn touched_by(
        &self,
        repo: &Path,
        commits: &[String],
        range: bool,
        filter: &str,
        writes: &mut Writes,
    ) -> GitResult<()> {
        if commits.is_empty() {
            return Ok(());
        }
        let mut args = vec![
            "log",
            "--format=",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-merges=first-parent",
            "--root",
            filter,
        ];
        if !range {
            args.push("--no-walk");
        }
        args.extend(commits.iter().map(String::as_str));
        args.push("--");
        self.gather(repo, &args, writes)
    }

    /// `IgnoredFiles` si algo de lo que se va a escribir está ocupado por un archivo ignorado.
    pub(super) fn keep_ignored(&self, repo: &Path, writes: &Writes) -> GitResult<()> {
        let mut there: BTreeSet<OsString> = writes
            .paths
            .iter()
            .filter_map(|path| in_the_way(repo, path))
            .collect();
        if !there.is_empty() {
            // Lo que ya está en el índice no es ignorado: se quita antes de preguntar, que así son pocas rutas.
            let index = self.read(Call::new(repo, ["ls-files", "-z"]))?;
            for tracked in names(&index.stdout) {
                there.remove(&tracked);
            }
        }
        let mut pending = there.iter().peekable();
        let mut found = Vec::new();
        while pending.peek().is_some() && found.len() < MAX_LISTED {
            let mut call = Call::new(
                repo,
                [
                    "--literal-pathspecs",
                    "ls-files",
                    "-o",
                    "-i",
                    "--exclude-standard",
                    "-z",
                    "--",
                ],
            );
            let mut size = 0;
            while size < BATCH
                && let Some(path) = pending.next()
            {
                size += path.as_bytes().len();
                call.args.push(path.clone());
            }
            let output = self.read(call)?;
            found.extend(
                output
                    .stdout
                    .split(|&byte| byte == 0)
                    .filter(|name| !name.is_empty())
                    .map(|name| mask::path(&String::from_utf8_lossy(name))),
            );
        }
        if found.is_empty() {
            return Ok(());
        }
        found.truncate(MAX_LISTED);
        Err(GitFailure {
            problem: GitProblem::IgnoredFiles,
            output: Some(found.join("\n")),
        })
    }

    /// Antes de pasar a `target`.
    pub(super) fn keep_ignored_from(&self, repo: &Path, target: &str) -> GitResult<()> {
        let mut writes = Writes::default();
        self.added_by(repo, target, &mut writes)?;
        self.keep_ignored(repo, &writes)
    }

    /// Antes de mezclar: solo lo que cambia la otra parte desde el antecesor común. Lo que aquí se dejó de seguir y
    /// allí sigue igual no se escribe.
    pub(super) fn keep_ignored_merging(&self, repo: &Path, other: &str) -> GitResult<()> {
        let range = format!("HEAD...{other}");
        let args = [
            "diff",
            "--no-renames",
            "--no-ext-diff",
            "--diff-filter=d",
            "--name-only",
            "-z",
            &range,
            "--",
        ];
        let mut writes = Writes::default();
        // Sin `HEAD` o sin antecesor común, todo lo que la otra tiene y aquí no.
        if self.gather(repo, &args, &mut writes).is_err() {
            self.added_by(repo, other, &mut writes)?;
        }
        self.keep_ignored(repo, &writes)
    }

    /// Antes de recolocar sobre `onto`: lo suyo y lo que escriben los commits propios al volver a aplicarse.
    pub(super) fn keep_ignored_rebasing(&self, repo: &Path, onto: &str) -> GitResult<()> {
        // Si ya está en la historia no hay nada que recolocar ni que escribir.
        let args = ["merge-base", "--is-ancestor", onto, "HEAD"];
        if self.look(Call::new(repo, args))?.ok() {
            return Ok(());
        }
        let mut writes = Writes::default();
        self.added_by(repo, onto, &mut writes)?;
        if self.head(repo)?.is_some() {
            let own = [format!("{onto}..HEAD")];
            self.touched_by(repo, &own, true, WRITTEN, &mut writes)?;
        }
        self.keep_ignored(repo, &writes)
    }
}

impl GitCli {
    /// `assume-unchanged` y `skip-worktree` esconden a git los cambios de la persona: ahí no se escribe.
    pub(super) fn nothing_hidden<'a>(
        &self,
        repo: &Path,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> GitResult<()> {
        let listed = self.read(Call::new(repo, ["ls-files", "-v", "-z"]).paths(paths))?;
        let hidden = listed
            .stdout
            .split(|&byte| byte == 0)
            .filter_map(<[u8]>::first)
            .any(|tag| tag.is_ascii_lowercase() || *tag == b'S');
        if listed.truncated || hidden {
            return Err(GitProblem::NotPossible.into());
        }
        Ok(())
    }
}
