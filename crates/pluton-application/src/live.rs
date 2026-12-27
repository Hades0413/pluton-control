//! Detalle en vivo: las ejecuciones que alguien está mirando actualizan sus trabajos y pasos.
//!
//! Lo muestrea la misma tarea que el planificador ([`crate::Scheduler::run`]), con sus mismas pausas. Hay una sola
//! fuente por ejecución aunque la miren varias vistas; cuando la suelta la última se deja de pedir y se cancela la
//! petición en curso, y con la ventana oculta no se pide nada. El estado de la ejecución sale de la caché, que mantiene
//! el planificador: al terminar se hace una última lectura y se acaba.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pluton_domain::id::{RepoId, RunId};
use pluton_domain::sync::SyncError;
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep_until, timeout};

use crate::ci::{GetRunDetail, RunDetail};
use crate::context::Context;
use crate::error::AppError;
use crate::pause::{Pauses, lock};
use crate::ports::{CiSource, Clock, ConfigRepository, DataRepository, FetchError, SecretStore};

/// Cada cuánto se actualiza. El criterio es de 15 s como mucho: queda margen para la petición.
const PERIOD: Duration = Duration::from_secs(10);
/// Una petición colgada no retrasa las demás más que esto.
const TIMEOUT: Duration = Duration::from_secs(10);
/// Intentos de la última lectura si falla por algo pasajero.
const FINAL_ATTEMPTS: u8 = 3;

/// Lo último que se sabe de una ejecución que se mira.
#[derive(Debug, Clone, Default)]
pub struct LiveRun {
    /// `None` hasta la primera lectura. Un error significa que no hay ni siquiera datos en caché que enseñar.
    pub latest: Option<Result<RunDetail, AppError>>,
    /// No habrá más actualizaciones: la ejecución terminó o no tiene sentido seguir pidiendo.
    pub finished: bool,
}

type Key = (RepoId, RunId);

struct Watched {
    sender: watch::Sender<LiveRun>,
    due: Instant,
    final_attempts: u8,
}

#[derive(Default)]
struct Registry {
    runs: HashMap<Key, Watched>,
    /// El muestreador terminó: ya no habrá actualizaciones.
    stopped: bool,
}

impl Registry {
    /// El receptor de una ejecución y si hay que despertar al muestreador.
    fn subscribe(&mut self, key: Key) -> (watch::Receiver<LiveRun>, bool) {
        if let Some(watched) = self.runs.get_mut(&key) {
            // Sin nadie mirando quedó a la espera: se lee enseguida.
            let unwatched = watched.sender.receiver_count() == 0;
            if unwatched {
                watched.due = Instant::now();
            }
            return (watched.sender.subscribe(), unwatched);
        }
        let (sender, receiver) = watch::channel(LiveRun::default());
        if self.stopped {
            // Sin emisor, el canal nace cerrado.
            return (receiver, false);
        }
        let watched = Watched {
            sender,
            due: Instant::now(),
            final_attempts: 0,
        };
        self.runs.insert(key, watched);
        (receiver, true)
    }
}

#[derive(Default)]
struct Shared {
    registry: Mutex<Registry>,
    added: Notify,
}

/// Las ejecuciones que se están mirando. Se obtiene de [`crate::Scheduler::live_runs`].
#[derive(Clone, Default)]
pub struct LiveRuns(Arc<Shared>);

impl LiveRuns {
    /// Se actualiza mientras exista algún receptor. Pedir la misma ejecución otra vez comparte la fuente. El canal se
    /// cierra cuando no habrá más.
    #[must_use]
    pub fn watch(&self, repo: RepoId, run: RunId) -> watch::Receiver<LiveRun> {
        let (receiver, wake) = lock(&self.0.registry).subscribe((repo, run));
        if wake {
            self.0.added.notify_one();
        }
        receiver
    }

    /// Olvida las que nadie mira y devuelve la que antes toca.
    fn next(&self) -> Option<(Key, Instant, watch::Sender<LiveRun>)> {
        let mut registry = lock(&self.0.registry);
        registry
            .runs
            .retain(|_, watched| watched.sender.receiver_count() > 0);
        registry
            .runs
            .iter()
            .min_by_key(|&(&key, watched)| (watched.due, key.1))
            .map(|(&key, watched)| (key, watched.due, watched.sender.clone()))
    }

    fn publish(&self, key: Key, started: Instant, reading: Reading) {
        let mut registry = lock(&self.0.registry);
        let Some(watched) = registry.runs.get_mut(&key) else {
            return;
        };
        watched.due = started + PERIOD;
        let finished = match reading.next {
            Next::Again => false,
            Next::Stop => true,
            Next::FinalFailed => {
                watched.final_attempts += 1;
                watched.final_attempts >= FINAL_ATTEMPTS
            }
        };
        watched.sender.send_replace(LiveRun {
            latest: Some(reading.latest),
            finished,
        });
        if finished {
            registry.runs.remove(&key);
        }
    }
}

/// Al acabar el muestreo se sueltan los emisores, para que nadie espere una actualización que no llegará.
struct Stop(LiveRuns);

impl Drop for Stop {
    fn drop(&mut self) {
        let mut registry = lock(&self.0.0.registry);
        registry.stopped = true;
        registry.runs.clear();
    }
}

enum Next {
    Again,
    Stop,
    /// Falló la última lectura de una ejecución terminada: se reintenta unas pocas veces.
    FinalFailed,
}

struct Reading {
    latest: Result<RunDetail, AppError>,
    next: Next,
}

pub(crate) struct Sampler<'a, G, S, D, C, K> {
    pub(crate) ci: &'a G,
    pub(crate) secrets: &'a S,
    pub(crate) data: &'a D,
    pub(crate) config: &'a C,
    pub(crate) clock: &'a K,
    pub(crate) ctx: Context,
    pub(crate) pauses: Arc<Mutex<Pauses>>,
}

impl<G, S, D, C, K> Sampler<'_, G, S, D, C, K>
where
    G: CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    /// Hasta que se suelte el emisor de `visible`.
    pub(crate) async fn run(&self, live: LiveRuns, mut visible: watch::Receiver<bool>) {
        let stop = Stop(live);
        let live = &stop.0;
        loop {
            if !*visible.borrow_and_update() {
                if visible.changed().await.is_err() {
                    return;
                }
                continue;
            }
            let next = live.next();
            let changed = match next {
                Some((key, due, sender)) if due <= Instant::now() => {
                    let started = Instant::now();
                    tokio::select! {
                        reading = self.read(key) => {
                            live.publish(key, started, reading);
                            Ok(())
                        }
                        // Nadie la mira ya: se cancela.
                        () = sender.closed() => Ok(()),
                        // Ventana oculta: se cancela y se pedirá al volver.
                        gone = async { visible.wait_for(|shown| !*shown).await.is_err() } => {
                            if gone { return; }
                            Ok(())
                        }
                    }
                }
                Some((_, due, _)) => tokio::select! {
                    () = sleep_until(due) => Ok(()),
                    () = live.0.added.notified() => Ok(()),
                    changed = visible.changed() => changed,
                },
                None => tokio::select! {
                    () = live.0.added.notified() => Ok(()),
                    changed = visible.changed() => changed,
                },
            };
            if changed.is_err() {
                return;
            }
        }
    }

    async fn read(&self, (repo, run): Key) -> Reading {
        let detail = GetRunDetail {
            ci: self.ci,
            secrets: self.secrets,
            data: self.data,
            config: self.config,
            clock: self.clock,
        };
        let loaded = match detail.load(&self.ctx, repo, run).await {
            Ok(loaded) => loaded,
            Err(error) => {
                let gone = matches!(error, AppError::NotFound | AppError::AccountNotFound);
                return Reading {
                    latest: Err(error),
                    next: if gone { Next::Stop } else { Next::Again },
                };
            }
        };
        let account = loaded.account.id;
        let now = self.clock.now();
        let paused = {
            let pauses = lock(&self.pauses);
            pauses.keyring(now).map(AppError::Secret).or_else(|| {
                pauses
                    .is_limited(account, now)
                    .then_some(AppError::Source(FetchError::Failed(SyncError::RateLimited)))
            })
        };
        if let Some(reason) = paused {
            return Reading {
                latest: detail.cached(&self.ctx, loaded, reason).await,
                next: Next::Again,
            };
        }

        let ended = loaded.has_ended();
        let refreshed = timeout(TIMEOUT, detail.refresh(&self.ctx, loaded.clone())).await;
        let latest = if let Ok(latest) = refreshed {
            latest
        } else {
            let reason = AppError::Source(FetchError::Failed(SyncError::Network));
            detail.cached(&self.ctx, loaded, reason).await
        };
        let error = match &latest {
            Ok(detail) => detail.refresh_error,
            Err(error) => Some(*error),
        };
        let now = self.clock.now();
        let next = match error {
            None if !ended => Next::Again,
            // Ya está la última lectura, o insistir no lo arregla.
            None
            | Some(
                AppError::MissingToken
                | AppError::Source(
                    FetchError::NoPermission
                    | FetchError::Unavailable
                    | FetchError::Failed(SyncError::Unauthorized),
                ),
            ) => Next::Stop,
            Some(AppError::Secret(error)) => {
                lock(&self.pauses).keyring_failed(error, now);
                Next::Again
            }
            Some(AppError::Source(FetchError::Failed(SyncError::RateLimited))) => {
                lock(&self.pauses).limit(account, now);
                Next::Again
            }
            Some(_) if ended => Next::FinalFailed,
            // Un fallo pasajero.
            Some(_) => Next::Again,
        };
        Reading { latest, next }
    }
}
