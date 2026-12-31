//! Llevar un commit fuera del repositorio y traerlo (parches), y buscar en qué commits entró o salió un código.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use pluton_domain::git::names::is_repo_path;
use pluton_domain::git::{CodeSearch, GitFailure, GitProblem, GitResult};

use super::act::refused;
use super::guard::read_small;
use super::{Call, GitCli, Mode};

/// Un parche más grande no se guarda ni se aplica.
const MAX_PATCH: usize = 32 * 1024 * 1024;
/// Nombres que se prueban si ya hay un archivo que se llama igual.
const MAX_NAMES: u32 = 100;
/// Letras del título que van en el nombre del archivo.
const MAX_TITLE: usize = 50;
/// Commits en los que se busca, como mucho: los mismos que enseña el historial.
pub(super) const MAX_SEARCHED: usize = 2000;
/// En cada tanda: así, si se acaba el tiempo, queda lo ya encontrado.
const BATCH: usize = 100;
/// Pasado esto no se empieza otra tanda.
const DEADLINE: Duration = Duration::from_secs(20);

/// El título como nombre de archivo: solo letras y cifras sencillas, así nunca es una ruta ni algo oculto.
fn file_name(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars().take(MAX_TITLE) {
        if c.is_ascii_alphanumeric() {
            name.push(c.to_ascii_lowercase());
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = name.trim_end_matches('-');
    if name.is_empty() { "commit" } else { name }.to_owned()
}

/// Lo que había antes de aplicar un parche, por si hay que devolverlo. Son enlaces duros: no ocupan, y git no escribe
/// encima de un archivo, lo borra y crea otro.
struct Kept {
    dir: PathBuf,
    /// Su sitio y su copia; sin copia, no había un archivo.
    files: Vec<(PathBuf, Option<PathBuf>)>,
}

/// Mueve un archivo a un sitio libre, también a otro disco. Nunca pisa ni sigue un enlace del destino.
fn move_to(from: &Path, to: &Path) -> bool {
    if fs::symlink_metadata(to).is_ok() {
        return false;
    }
    fs::rename(from, to).is_ok()
        || (fs::symlink_metadata(from).is_ok_and(|found| found.is_file())
            && fs::copy(from, to).is_ok()
            && fs::remove_file(from).is_ok())
}

/// Quita una carpeta si dentro solo hay carpetas vacías.
fn remove_empty(folder: &Path) {
    for inside in fs::read_dir(folder).into_iter().flatten().flatten() {
        if inside.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_empty(&inside.path());
        }
    }
    // Con algo dentro, no se borra.
    fs::remove_dir(folder).ok();
}

impl Kept {
    fn keep(repo: &Path, paths: &BTreeSet<String>) -> GitResult<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = GitCli::git_dir(repo)
            .ok_or(GitProblem::Failed)?
            .join(format!(
                "pluton-patch-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&dir).map_err(|_| GitProblem::Failed)?;
        let mut kept = Self {
            dir,
            files: Vec::new(),
        };
        let mut index = Vec::new();
        for (at, path) in paths.iter().enumerate() {
            let target = repo.join(path);
            let copy = kept.dir.join(at.to_string());
            let copy = match fs::symlink_metadata(&target) {
                Ok(found) if found.is_file() || found.is_symlink() => {
                    let linked = fs::hard_link(&target, &copy).is_ok()
                        || (found.is_file() && fs::copy(&target, &copy).is_ok());
                    if !linked {
                        kept.forget();
                        return refused(GitProblem::Failed);
                    }
                    Some(copy)
                }
                _ => None,
            };
            index.push(format!("{at}\t{path}\n"));
            kept.files.push((target, copy));
        }
        // Para reconocer cada copia si hay que buscarla a mano.
        if fs::write(kept.dir.join("paths.txt"), index.concat()).is_err() {
            kept.forget();
            return refused(GitProblem::Failed);
        }
        Ok(kept)
    }

    /// Todo como estaba. Lo que haya ahora se aparta, no se borra: puede ser de otro programa que acaba de guardar.
    /// `true` si no ha quedado nada en la copia que haga falta.
    fn restore(&self) -> bool {
        let mut clean = true;
        let mut missing = Vec::new();
        for (at, (target, copy)) in self.files.iter().enumerate() {
            let now = fs::symlink_metadata(target).ok();
            let before = copy
                .as_ref()
                .and_then(|copy| fs::symlink_metadata(copy).ok());
            let untouched = match (&before, &now) {
                (Some(before), Some(now)) => (before.dev(), before.ino()) == (now.dev(), now.ino()),
                (None, now) => now.as_ref().is_none_or(fs::Metadata::is_dir),
                (Some(_), None) => false,
            };
            if untouched {
                continue;
            }
            if now.is_some_and(|now| !now.is_dir()) {
                clean = false;
                move_to(target, &self.dir.join(format!("{at}-after")));
            }
            if let Some(copy) = copy {
                missing.push((target, copy));
            }
        }
        // Con lo nuevo ya apartado: una carpeta pudo ocupar el sitio de un archivo.
        for (target, copy) in missing {
            if target.is_dir() {
                remove_empty(target);
            }
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder).ok();
            }
            clean &= move_to(copy, target);
        }
        clean
    }

    fn forget(&self) {
        fs::remove_dir_all(&self.dir).ok();
    }
}

impl GitCli {
    /// Un archivo nuevo en `folder` con el commit entero; nunca pisa otro. Devuelve cómo se llama.
    pub(super) fn export_patch(&self, repo: &Path, sha: &str, folder: &Path) -> GitResult<String> {
        let about = self.read(Call::new(
            repo,
            [
                "show",
                "-s",
                "--no-show-signature",
                "--format=%P%n%s%n%b",
                sha,
                "--",
            ],
        ))?;
        let about = about.line();
        let (parents, title) = about.split_once('\n').unwrap_or((&about, ""));
        // Una mezcla no tiene parche propio, y git daría sin avisar el del commit anterior.
        // Con unas diferencias escritas en el mensaje, al aplicarlo entrarían también.
        let diff = |line: &str| line.starts_with("diff --git ") || line.starts_with("--- ");
        if parents.contains(' ') || title.lines().any(diff) {
            return refused(GitProblem::NotPossible);
        }
        let config = self.config(repo)?;
        // Todo dicho aquí: los ajustes (`format.*`, `diff.*`) meterían un archivo cualquiera o harían un parche que
        // luego no se puede aplicar.
        let args = [
            "format-patch",
            "-1",
            "--stdout",
            "--binary",
            "-U3",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--submodule=short",
            "--no-ext-diff",
            "--no-textconv",
            "--no-signature",
            "--no-attach",
            "--no-cover-letter",
            "--no-notes",
            "--no-base",
            "--no-thread",
            "--no-to",
            "--no-cc",
            "--no-add-header",
            sha,
            "--",
        ];
        let patch = self.read(Call::new(repo, args).with(&config.neutral).cap(MAX_PATCH))?;
        // Tampoco un commit vacío.
        if patch.truncated || patch.stdout.is_empty() {
            return refused(GitProblem::NotPossible);
        }
        let name = file_name(title.lines().next().unwrap_or_default());
        for at in 1..=MAX_NAMES {
            let file = if at == 1 {
                format!("{name}.patch")
            } else {
                format!("{name}-{at}.patch")
            };
            let target = folder.join(&file);
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(mut out) => {
                    if out.write_all(&patch.stdout).is_err() {
                        // A medias no sirve, y es nuestro.
                        fs::remove_file(&target).ok();
                        return refused(GitProblem::Failed);
                    }
                    return Ok(file);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(_) => return refused(GitProblem::Failed),
            }
        }
        refused(GitProblem::Failed)
    }

    /// Las rutas que tocaría un parche, también las que quitaría al cambiar un nombre.
    fn patch_paths(&self, repo: &Path, patch: &[u8]) -> GitResult<BTreeSet<String>> {
        let mut paths = BTreeSet::new();
        for reverse in [false, true] {
            let mut args = vec!["apply", "--numstat", "-z"];
            if reverse {
                args.push("-R");
            }
            args.push("-");
            let output = self.read(Call::new(repo, args).input(patch.to_vec()))?;
            for entry in output.stdout.split(|&byte| byte == 0) {
                let Some(name) = entry.splitn(3, |&byte| byte == b'\t').nth(2) else {
                    continue;
                };
                // Lo que no se puede nombrar no se podría devolver a su sitio.
                match std::str::from_utf8(name) {
                    Ok(name) if is_repo_path(name) => paths.insert(name.to_owned()),
                    _ => return refused(GitProblem::NotPossible),
                };
            }
            if output.truncated {
                return refused(GitProblem::NotPossible);
            }
        }
        Ok(paths)
    }

    /// Pone los cambios de un parche en la carpeta, sin commit: o entra entero o queda todo como estaba. Git no deja que
    /// salga del repositorio, que siga enlaces ni que toque `.git`.
    pub(super) fn import_patch(
        &self,
        repo: &Path,
        file: &Path,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let Some(patch) = read_small(file, MAX_PATCH as u64) else {
            return refused(GitProblem::NotPossible);
        };
        let check = ["apply", "--check", "--whitespace=nowarn", "-"];
        let rejected = |failure: GitFailure| match failure.problem {
            GitProblem::Failed => GitFailure {
                problem: GitProblem::PatchRejected,
                ..failure
            },
            _ => failure,
        };
        self.read(Call::new(repo, check).input(patch.clone()))
            .map_err(rejected)?;
        // Git borra primero todo lo que va a cambiar: si luego no puede escribir, se habría perdido lo no guardado.
        let kept = Kept::keep(repo, &self.patch_paths(repo, &patch)?)?;
        let args = ["apply", "--whitespace=nowarn", "-"];
        if cancel.load(Ordering::Relaxed) {
            kept.forget();
            return refused(GitProblem::Cancelled);
        }
        // Sin poder cortarlo: a medias, faltarían archivos.
        let output = match self.call(Mode::Write, Call::new(repo, args).input(patch).patient()) {
            Ok(output) if output.ok() => {
                kept.forget();
                return Ok(());
            }
            // Ha cambiado algo desde la comprobación: git lo mira todo antes de escribir y no ha tocado nada.
            Ok(output) if output.code == Some(1) => {
                kept.forget();
                return Err(rejected(self.failure(&output)));
            }
            output => output,
        };
        let failure = match output {
            Ok(output) => self.failure(&output),
            Err(failure) => failure,
        };
        if kept.restore() {
            kept.forget();
            return Err(failure);
        }
        // Lo apartado, o lo que no ha podido volver, sigue en la copia: se dice dónde.
        let said = failure.output.unwrap_or_default();
        Err(GitFailure {
            output: self.report(&format!("{said}\n{}", kept.dir.display())),
            ..failure
        })
    }

    /// Los commits que añadieron o quitaron ese texto, entre los que enseña el historial.
    pub(super) fn find_code(&self, repo: &Path, text: &str, max: usize) -> GitResult<CodeSearch> {
        let started = Instant::now();
        // Solo una a la vez: lo que se buscaba antes ya no interesa.
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(
            &mut *self
                .searching
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            Arc::clone(&cancel),
        )
        .store(true, Ordering::Relaxed);
        let mut found = CodeSearch {
            shas: Vec::new(),
            searched: 0,
            complete: true,
        };
        let count = format!("-n{}", max + 1);
        let mut args = vec![
            "rev-list",
            "--topo-order",
            &count,
            "--branches",
            "--remotes",
            "--tags",
        ];
        if self.head(repo)?.is_some() {
            args.push("HEAD");
        }
        args.push("--");
        let listed = self.read(Call::new(repo, args))?;
        let config = self.config(repo)?;
        let wanted = format!("-S{text}");
        let shas: Vec<&[u8]> = listed
            .stdout
            .split(|&byte| byte == b'\n')
            .filter(|sha| !sha.is_empty())
            .collect();
        found.complete = shas.len() <= max && !listed.truncated;
        for batch in shas[..shas.len().min(max)].chunks(BATCH) {
            let left = DEADLINE.saturating_sub(started.elapsed());
            if left < Duration::from_secs(1) {
                found.complete = false;
                break;
            }
            let args = [
                "log",
                "--no-walk=unsorted",
                // También el primer commit y lo que se escribe al resolver una mezcla.
                "--root",
                "-c",
                "-s",
                "--stdin",
                "--format=%H",
                "--no-show-signature",
                "--no-ext-diff",
                "--no-textconv",
                "--ignore-submodules=all",
                "--regexp-ignore-case",
                &wanted,
            ];
            let mut input = batch.join(&b'\n');
            input.push(b'\n');
            let call = Call::new(repo, args)
                .with(&config.neutral)
                .input(input)
                .cancel(&cancel)
                .within(left);
            let output = match self.read(call) {
                Err(failure) if failure.problem == GitProblem::TimedOut => {
                    found.complete = false;
                    break;
                }
                output => output?,
            };
            found.complete &= !output.truncated;
            found.searched += u32::try_from(batch.len()).unwrap_or(u32::MAX);
            found.shas.extend(
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned),
            );
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Kept, file_name};

    #[test]
    fn a_title_never_becomes_a_path() {
        for (title, name) in [
            ("Arregla el pago (#12)", "arregla-el-pago-12"),
            ("../../.bashrc", "bashrc"),
            ("/etc/x", "etc-x"),
            ("ñ", "commit"),
            ("", "commit"),
        ] {
            assert_eq!(file_name(title), name, "{title}");
        }
    }

    /// Si otro programa guarda mientras tanto, lo suyo se aparta: ni se pisa ni se borra.
    #[test]
    fn restoring_never_deletes_what_another_program_saved() {
        let repo = std::env::temp_dir().join(format!("pluton-kept-{}", std::process::id()));
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join("a"), "before").unwrap();
        fs::write(repo.join("same"), "same").unwrap();
        let paths = ["a", "new", "same"].map(str::to_owned).into();
        let kept = Kept::keep(&repo, &paths).unwrap();
        fs::write(repo.join("a.tmp"), "saved now").unwrap();
        fs::rename(repo.join("a.tmp"), repo.join("a")).unwrap();
        fs::write(repo.join("new"), "also mine").unwrap();

        assert!(!kept.restore());

        let read = |path: std::path::PathBuf| fs::read_to_string(path).unwrap();
        assert_eq!(read(repo.join("a")), "before");
        assert_eq!(read(repo.join("same")), "same");
        assert!(!repo.join("new").exists());
        assert_eq!(read(kept.dir.join("0-after")), "saved now");
        assert_eq!(read(kept.dir.join("1-after")), "also mine");
        fs::remove_dir_all(&repo).unwrap();
    }
}
