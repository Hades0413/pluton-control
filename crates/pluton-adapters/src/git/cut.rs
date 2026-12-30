//! Lo que escribe en la carpeta de trabajo no se corta a medias: después no habría forma segura de distinguir lo que dejó
//! git de lo que escribió la persona. Solo un plazo muy largo lo para, y entonces no se limpia nada: se avisa y, si
//! había algo recolocándose, ya solo se puede dejar como estaba.

use std::fs;
use std::path::{Path, PathBuf};

use pluton_domain::git::{GitFailure, GitProblem, GitResult};

use super::guard::read_text;
use super::{Call, GitCli};

/// Marca en la carpeta de lo que está a medias: git no terminó de responder y continuar podría saltarse un commit.
const BROKEN: &str = "pluton-interrupted";
/// Al empezar a recolocar esa carpeta aún no existe: se apunta de qué commit se partía.
const STARTING: &str = "pluton-rebasing";

/// La marca se pone antes, por si es la aplicación la que se cierra, y se quita en cuanto git responde.
fn marked(mark: Option<PathBuf>, text: &str, run: impl FnOnce() -> GitResult<()>) -> GitResult<()> {
    if let Some(mark) = &mark {
        fs::write(mark, text).map_err(|_| GitProblem::Failed)?;
    }
    let done = run();
    let answered = !matches!(
        done,
        Err(GitFailure {
            problem: GitProblem::TimedOut,
            ..
        })
    );
    if answered && let Some(mark) = mark {
        fs::remove_file(mark).ok();
    }
    done
}

impl GitCli {
    /// Empezar a recolocar.
    pub(super) fn starting(
        &self,
        repo: &Path,
        run: impl FnOnce() -> GitResult<()>,
    ) -> GitResult<()> {
        let head = self.head(repo)?.unwrap_or_default();
        marked(
            Self::git_dir(repo).map(|dir| dir.join(STARTING)),
            &head,
            run,
        )
    }

    /// Seguir con lo que está a medias.
    pub(super) fn resuming(repo: &Path, run: impl FnOnce() -> GitResult<()>) -> GitResult<()> {
        let folder = Self::git_dir(repo).and_then(|dir| {
            ["rebase-merge", "rebase-apply", "sequencer"]
                .iter()
                .map(|name| dir.join(name))
                .find(|folder| folder.is_dir())
        });
        marked(folder.map(|folder| folder.join(BROKEN)), "", run)
    }

    /// Ya se ha dejado: la marca no debe valer para lo siguiente que empiece en el mismo commit.
    pub(super) fn forget_start(repo: &Path) {
        if let Some(dir) = Self::git_dir(repo) {
            fs::remove_file(dir.join(STARTING)).ok();
        }
    }

    /// Si solo cabe dejar lo que está a medias.
    pub(super) fn broken(repo: &Path) -> bool {
        let Some(dir) = Self::git_dir(repo) else {
            return false;
        };
        let started = read_text(&dir.join(STARTING), 4096);
        ["rebase-merge", "rebase-apply", "sequencer"]
            .iter()
            .any(|folder| {
                let folder = dir.join(folder);
                // Una marca vieja no vale para otra recolocación.
                folder.join(BROKEN).exists()
                    || (!started.trim().is_empty()
                        && ["orig-head", "head"].iter().any(|name| {
                            read_text(&folder.join(name), 4096).trim() == started.trim()
                        }))
            })
    }

    /// Mezclar o recolocar con otra cosa a medias la desharía.
    pub(super) fn nothing_going_on(repo: &Path) -> GitResult<()> {
        if Self::operation(repo).is_some() {
            return Err(GitProblem::NotPossible.into());
        }
        Ok(())
    }

    /// Cambiar algo de aquí sin cortarlo a medias: cancelar solo vale antes de empezar.
    pub(super) fn whole(
        &self,
        call: Call<'_>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> GitResult<super::Output> {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(GitProblem::Cancelled.into());
        }
        self.write(call.patient())
    }
}
