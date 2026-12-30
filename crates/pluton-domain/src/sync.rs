//! Estado de la sincronización. Los fallos son una enumeración: un mensaje libre podría llevar un token.

use std::time::Duration;

use crate::id::AccountId;
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resource {
    Repos,
    DependabotAlerts,
    SecretAlerts,
    PullRequests,
    Runs,
    Deployments,
}

impl Resource {
    /// Todas las fuentes que se esperan de cada cuenta.
    pub const ALL: [Self; 6] = [
        Self::Repos,
        Self::DependabotAlerts,
        Self::SecretAlerts,
        Self::PullRequests,
        Self::Runs,
        Self::Deployments,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncError {
    Network,
    /// Hubo conexión, pero la respuesta no llegó a tiempo.
    Slow,
    RateLimited,
    Unauthorized,
    Forbidden,
    Server,
    InvalidResponse,
    /// No se pudo leer el token: llavero bloqueado o no disponible.
    Keyring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncFailure {
    pub error: SyncError,
    pub at: Timestamp,
}

/// Una fuente: un recurso de una cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncState {
    pub account_id: AccountId,
    pub resource: Resource,
    pub last_ok: Option<Timestamp>,
    pub last_error: Option<SyncFailure>,
}

impl SyncState {
    /// El último intento salió bien. Sin ningún intento correcto, no.
    #[must_use]
    pub fn last_attempt_succeeded(&self) -> bool {
        self.last_ok
            .is_some_and(|ok| self.last_error.is_none_or(|failure| failure.at < ok))
    }

    /// El último intento salió bien y no hace más de `max_age`.
    #[must_use]
    pub fn is_fresh(&self, now: Timestamp, max_age: Duration) -> bool {
        self.last_attempt_succeeded() && self.last_ok.is_some_and(|ok| now.since(ok) <= max_age)
    }
}

#[cfg(test)]
mod tests {
    use super::{Resource, SyncError, SyncFailure, SyncState};
    use crate::id::AccountId;
    use crate::time::Timestamp;
    use std::time::Duration;

    fn state(last_ok: Option<i64>, last_error: Option<i64>) -> SyncState {
        SyncState {
            account_id: AccountId(1),
            resource: Resource::Runs,
            last_ok: last_ok.map(Timestamp),
            last_error: last_error.map(|at| SyncFailure {
                error: SyncError::Network,
                at: Timestamp(at),
            }),
        }
    }

    #[test]
    fn only_the_latest_attempt_counts() {
        assert!(state(Some(10), None).last_attempt_succeeded());
        assert!(state(Some(10), Some(9)).last_attempt_succeeded());
        assert!(!state(Some(10), Some(10)).last_attempt_succeeded());
        assert!(!state(Some(10), Some(11)).last_attempt_succeeded());
        assert!(!state(None, None).last_attempt_succeeded());
        assert!(!state(None, Some(1)).last_attempt_succeeded());
    }

    #[test]
    fn freshness_has_a_maximum_age() {
        let max_age = Duration::from_secs(60);

        assert!(state(Some(40), None).is_fresh(Timestamp(100), max_age));
        assert!(!state(Some(39), None).is_fresh(Timestamp(100), max_age));
        assert!(!state(Some(90), Some(95)).is_fresh(Timestamp(100), max_age));
    }
}
