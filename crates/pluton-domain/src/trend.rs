//! La evolución: una foto al día con **solo números** (nunca nombres de repositorios ni de propietarios). Lo que no se
//! sabe no es cero: un dato sin consultar, sin permiso o atrasado no cuenta, y un día sin foto es un hueco.

use crate::access::Availability;
use crate::repo::{AlertCounts, CiStatus, RepoHealth};
use crate::time::Timestamp;

/// Días que se conservan.
pub const TREND_DAYS: usize = 400;
/// Lo que tarda en dejar de valer una lectura para la foto de hoy. Un repositorio en reposo se consulta cada hora.
pub const FRESH_SECS: i64 = 24 * 60 * 60;

/// Un número y sobre cuántos repositorios se ha contado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measure<T> {
    pub value: T,
    /// Con el dato leído en las últimas [`FRESH_SECS`].
    pub counted: u32,
    /// Los que deberían tenerlo: sin permiso o sin la función no entran.
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    /// Días desde 1970 en la hora local.
    pub day: i32,
    /// Marca de lo que se contaba (exclusiones, ocultos y cuentas). Si cambia, los números no son comparables.
    pub scope: u16,
    pub alerts: Option<Measure<AlertCounts>>,
    pub pull_requests: Option<Measure<u32>>,
    /// Repositorios con la CI de la rama principal en rojo.
    pub broken: Option<Measure<u32>>,
}

impl Snapshot {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.alerts.is_none() && self.pull_requests.is_none() && self.broken.is_none()
    }
}

/// `None` si no hay ninguna lectura reciente: no es un cero.
fn measure<T: Copy, S: Default>(
    readings: impl Iterator<Item = (Availability<T>, Option<Timestamp>)>,
    now: Timestamp,
    add: impl Fn(&mut S, T),
) -> Option<Measure<S>> {
    let mut found = Measure {
        value: S::default(),
        counted: 0,
        total: 0,
    };
    for (reading, updated) in readings {
        match reading {
            Availability::NoPermission | Availability::Unavailable => {}
            Availability::NotSynced => found.total += 1,
            Availability::Known(value) => {
                found.total += 1;
                if updated.is_some_and(|at| now.0.saturating_sub(at.0) <= FRESH_SECS) {
                    found.counted += 1;
                    add(&mut found.value, value);
                }
            }
        }
    }
    (found.counted > 0).then_some(found)
}

/// La foto de ahora.
#[must_use]
pub fn snapshot(day: i32, scope: u16, repos: &[RepoHealth], now: Timestamp) -> Snapshot {
    Snapshot {
        day,
        scope,
        alerts: measure(
            repos.iter().map(|r| (r.dependabot, r.updated.dependabot)),
            now,
            |sum: &mut AlertCounts, one: AlertCounts| {
                sum.critical += one.critical;
                sum.high += one.high;
                sum.medium += one.medium;
                sum.low += one.low;
            },
        ),
        pull_requests: measure(
            repos
                .iter()
                .map(|r| (r.open_pull_requests, r.updated.pull_requests)),
            now,
            |sum: &mut u32, one: u32| *sum += one,
        ),
        broken: measure(
            repos.iter().map(|r| (r.default_branch_ci, r.updated.runs)),
            now,
            |sum: &mut u32, status: CiStatus| *sum += u32::from(status == CiStatus::Broken),
        ),
    }
}

/// Se queda con la lectura que cubra al menos la misma proporción de repositorios que la anterior del día.
fn better<T: Copy>(old: Option<Measure<T>>, new: Option<Measure<T>>) -> Option<Measure<T>> {
    match (old, new) {
        (Some(old), Some(new)) => {
            let covers = u64::from(new.counted) * u64::from(old.total)
                >= u64::from(old.counted) * u64::from(new.total);
            Some(if covers { new } else { old })
        }
        (old, new) => new.or(old),
    }
}

/// Anota la foto en su día y descarta lo más antiguo. Devuelve si algo ha cambiado.
pub fn record(history: &mut Vec<Snapshot>, new: Snapshot) -> bool {
    let before = history.clone();
    match history.binary_search_by_key(&new.day, |each| each.day) {
        Ok(at) => {
            let old = history[at];
            // Si ha cambiado lo que se cuenta, lo de esta mañana podía incluir lo que ya no: se sustituye entero.
            let merged = if old.scope == new.scope {
                Snapshot {
                    alerts: better(old.alerts, new.alerts),
                    pull_requests: better(old.pull_requests, new.pull_requests),
                    broken: better(old.broken, new.broken),
                    ..new
                }
            } else {
                new
            };
            if merged.is_empty() {
                history.remove(at);
            } else {
                history[at] = merged;
            }
        }
        Err(at) if !new.is_empty() => history.insert(at, new),
        Err(_) => {}
    }
    let excess = history.len().saturating_sub(TREND_DAYS);
    history.drain(..excess);
    *history != before
}
