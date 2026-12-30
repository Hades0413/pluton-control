//! Ejecutar `git`: sin intérprete, con el entorno limpio, en su propio grupo de procesos, con tope de tiempo y de
//! memoria, y sin que nada de lo que se habla llegue a los registros.

use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pluton_domain::git::{GitFailure, GitProblem, GitResult};
use rustix::process::{Pid, Signal, kill_process_group};

/// Cada cuánto se mira si hay que cortar.
const TICK: Duration = Duration::from_millis(50);
/// Lo que se le da para irse por las buenas, y a sus hijos para soltar la salida al acabar.
const GRACE: Duration = Duration::from_secs(2);
const MAX_STDERR: usize = 64 * 1024;

/// Las variables heredadas que harían que git mirase otro repositorio o leyese otra cosa.
const DROPPED: [&str; 27] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_INDEX_VERSION",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_GRAFT_FILE",
    "GIT_REPLACE_REF_BASE",
    "GIT_EXTERNAL_DIFF",
    "GIT_DIFF_OPTS",
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
    "GIT_ATTR_SOURCE",
    "GIT_ALLOW_PROTOCOL",
    "GIT_REFLOG_ACTION",
    // Cambiaría el idioma de lo que se reconoce.
    "LANGUAGE",
];

fn dropped(name: &OsString) -> bool {
    let name = name.to_string_lossy();
    DROPPED.contains(&name.as_ref())
        || name.starts_with("GIT_CONFIG_KEY_")
        || name.starts_with("GIT_CONFIG_VALUE_")
}

/// Cómo se le habla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Mirar: no escribe el índice, no ejecuta nada del repositorio y no puede conectar.
    Read,
    Write,
}

pub(super) struct Run<'a> {
    pub(super) program: &'a str,
    pub(super) dir: &'a Path,
    pub(super) args: Vec<OsString>,
    /// Ajustes de más, como variables `GIT_CONFIG_*`: valen con cualquier nombre.
    pub(super) config: &'a [(String, String)],
    pub(super) stdin: Option<Vec<u8>>,
    pub(super) mode: Mode,
    pub(super) max_output: usize,
    pub(super) timeout: Duration,
    pub(super) cancel: Option<&'a AtomicBool>,
    /// Git no puede subir más allá de aquí a buscar otro repositorio.
    pub(super) ceiling: Option<&'a Path>,
    /// Para que un `core.worktree` no lleve a otra carpeta.
    pub(super) work_tree: Option<&'a Path>,
    /// Variables de más, propias de esta orden.
    pub(super) env: Vec<(&'static str, OsString)>,
}

#[derive(Default)]
struct Capture {
    bytes: Vec<u8>,
    truncated: bool,
}

#[derive(Clone)]
pub(super) struct Output {
    pub(super) code: Option<i32>,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
    /// No cabía todo.
    pub(super) truncated: bool,
}

impl Output {
    pub(super) fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// La salida sin el salto final.
    pub(super) fn line(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim_end().to_owned()
    }
}

/// Lee hasta el final aunque ya no quepa: si no, el proceso se quedaría esperando.
fn drain(
    mut from: impl Read + Send + 'static,
    max: usize,
    keep_end: bool,
    done: Sender<()>,
) -> Arc<Mutex<Capture>> {
    let capture = Arc::new(Mutex::new(Capture::default()));
    let shared = Arc::clone(&capture);
    thread::spawn(move || {
        let mut chunk = [0_u8; 8192];
        loop {
            let read = match from.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let mut capture = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let room = max.saturating_sub(capture.bytes.len());
            if keep_end {
                capture.bytes.extend_from_slice(&chunk[..read]);
                let extra = capture.bytes.len().saturating_sub(max);
                capture.truncated |= extra > 0;
                capture.bytes.drain(..extra);
            } else {
                capture.bytes.extend_from_slice(&chunk[..read.min(room)]);
                capture.truncated |= read > room;
            }
        }
        // Si ya nadie espera, no importa.
        done.send(()).ok();
    });
    capture
}

fn take(capture: &Mutex<Capture>) -> Capture {
    std::mem::take(&mut *capture.lock().unwrap_or_else(PoisonError::into_inner))
}

/// A todo el grupo: el `ssh` o el *hook* que haya lanzado también se van.
fn kill(child: &Child, signal: Signal) {
    // Si ya no queda nadie, no hay nada que hacer.
    kill_process_group(Pid::from_child(child), signal).ok();
}

fn command(run: &Run<'_>, env: &[(OsString, OsString)]) -> Command {
    let mut command = Command::new(run.program);
    command
        .env_clear()
        .envs(
            env.iter()
                .filter(|(name, _)| !dropped(name))
                .map(|(name, value)| (name, value)),
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        .env("LC_ALL", "C.UTF-8")
        .current_dir(run.dir)
        .args(&run.args)
        .process_group(0)
        .stdin(if run.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ceiling) = run.ceiling {
        command.env("GIT_CEILING_DIRECTORIES", ceiling);
    }
    if let Some(work_tree) = run.work_tree {
        command.env("GIT_WORK_TREE", work_tree);
    }
    command.envs(run.env.iter().map(|(name, value)| (name, value)));
    if run.mode == Mode::Read {
        command
            .env("GIT_OPTIONAL_LOCKS", "0")
            // Ni siquiera para traer lo que falte en un clon parcial.
            .env("GIT_ALLOW_PROTOCOL", "none");
    }
    if !run.config.is_empty() {
        command.env("GIT_CONFIG_COUNT", run.config.len().to_string());
        for (index, (key, value)) in run.config.iter().enumerate() {
            command
                .env(format!("GIT_CONFIG_KEY_{index}"), key)
                .env(format!("GIT_CONFIG_VALUE_{index}"), value);
        }
    }
    command
}

/// # Errors
///
/// Si no está instalado, se corta o tarda demasiado. Un código de salida distinto de cero no es un error aquí.
pub(super) fn run(mut run: Run<'_>, env: &[(OsString, OsString)]) -> GitResult<Output> {
    let failure = |problem: GitProblem| GitFailure::from(problem);
    if run
        .cancel
        .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
    {
        return Err(failure(GitProblem::Cancelled));
    }
    let mut child = command(&run, env).spawn().map_err(|error| {
        failure(if error.kind() == ErrorKind::NotFound && run.dir.is_dir() {
            GitProblem::GitMissing
        } else {
            GitProblem::RepoUnavailable
        })
    })?;
    if let (Some(bytes), Some(mut stdin)) = (run.stdin.take(), child.stdin.take()) {
        // En otro hilo: si git no la lee entera, no se queda nada colgado.
        thread::spawn(move || stdin.write_all(&bytes).ok());
    }
    let (done, finished) = mpsc::channel();
    let stdout = child
        .stdout
        .take()
        .map(|pipe| drain(pipe, run.max_output, false, done.clone()));
    let stderr = child
        .stderr
        .take()
        .map(|pipe| drain(pipe, MAX_STDERR, true, done.clone()));
    drop(done);

    let deadline = Instant::now() + run.timeout;
    let mut open = 2;
    let mut stopped: Option<(GitProblem, Instant)> = None;
    let mut exited: Option<Instant> = None;
    while open > 0 {
        match finished.recv_timeout(TICK) {
            Ok(()) => {
                open -= 1;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Some((_, at)) = stopped {
            if at.elapsed() > GRACE {
                kill(&child, Signal::KILL);
            }
            if at.elapsed() > GRACE * 2 {
                break;
            }
            continue;
        }
        let cancelled = run
            .cancel
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed));
        if cancelled || Instant::now() > deadline {
            let why = if cancelled {
                GitProblem::Cancelled
            } else {
                GitProblem::TimedOut
            };
            kill(&child, Signal::TERM);
            stopped = Some((why, Instant::now()));
        } else if matches!(child.try_wait(), Ok(Some(_))) {
            // Algo que dejó en marcha sigue con la salida abierta: no se le espera.
            if exited.get_or_insert_with(Instant::now).elapsed() > GRACE {
                break;
            }
        }
    }
    let status = child.wait().map_err(|_| failure(GitProblem::Failed))?;
    if let Some((why, _)) = stopped {
        return Err(failure(why));
    }
    let stdout = stdout.as_deref().map_or_default(take);
    Ok(Output {
        code: status.code(),
        stdout: stdout.bytes,
        stderr: stderr.as_deref().map_or_default(take).bytes,
        truncated: stdout.truncated,
    })
}
