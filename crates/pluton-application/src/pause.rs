//! Las pausas tras un límite de peticiones o un fallo del llavero. Las comparten el planificador y el detalle en vivo:
//! lo que frena a uno frena al otro.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pluton_domain::id::AccountId;
use pluton_domain::time::Timestamp;

use crate::ports::SecretError;

/// Pausa de una cuenta tras un límite de peticiones; se duplica mientras se repita.
const RATE_PAUSE: (Duration, Duration) = (Duration::from_mins(1), Duration::from_mins(15));
/// Lo mismo si falla el llavero, para no insistir. Mostrar la ventana la levanta.
const KEYRING_PAUSE: (Duration, Duration) = (Duration::from_mins(5), Duration::from_hours(1));

/// Pausa creciente tras fallos repetidos.
#[derive(Debug, Clone, Copy)]
struct Pause {
    until: Timestamp,
    length: Duration,
}

impl Pause {
    fn next(previous: Option<Self>, now: Timestamp, (first, max): (Duration, Duration)) -> Self {
        // Dos peticiones a la vez que chocan con lo mismo no la alargan dos veces.
        if let Some(pause) = previous.filter(|pause| pause.holds(now)) {
            return pause;
        }
        let length = previous.map_or(first, |pause| pause.length.saturating_mul(2).min(max));
        let secs = i64::try_from(length.as_secs()).unwrap_or(i64::MAX);
        Self {
            until: Timestamp(now.0.saturating_add(secs)),
            length,
        }
    }

    fn holds(self, now: Timestamp) -> bool {
        // Si el reloj se atrasa, la pausa no se alarga más de lo previsto.
        now < self.until && self.until.since(now) <= self.length
    }
}

#[derive(Debug, Default)]
pub(crate) struct Pauses {
    limited: HashMap<AccountId, Pause>,
    keyring: Option<(Pause, SecretError)>,
}

/// El cerrojo nunca se retiene en una espera y protege datos sustituibles: envenenado, se sigue usando.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pauses {
    pub(crate) fn is_limited(&self, account: AccountId, now: Timestamp) -> bool {
        self.limited
            .get(&account)
            .is_some_and(|pause| pause.holds(now))
    }

    pub(crate) fn limit(&mut self, account: AccountId, now: Timestamp) {
        let previous = self.limited.get(&account).copied();
        self.limited
            .insert(account, Pause::next(previous, now, RATE_PAUSE));
    }

    /// Una pasada sin límite: la siguiente pausa vuelve a ser la corta. No levanta la que esté en curso.
    pub(crate) fn account_worked(&mut self, account: AccountId, now: Timestamp) {
        if !self.is_limited(account, now) {
            self.limited.remove(&account);
        }
    }

    /// El fallo del llavero por el que todavía no hay que volver a pedirle nada.
    pub(crate) fn keyring(&self, now: Timestamp) -> Option<SecretError> {
        self.keyring
            .filter(|(pause, _)| pause.holds(now))
            .map(|(_, error)| error)
    }

    pub(crate) fn keyring_failed(&mut self, error: SecretError, now: Timestamp) {
        let previous = self.keyring.map(|(pause, _)| pause);
        self.keyring = Some((Pause::next(previous, now, KEYRING_PAUSE), error));
    }

    pub(crate) fn keyring_worked(&mut self, now: Timestamp) {
        if self.keyring(now).is_none() {
            self.keyring = None;
        }
    }

    pub(crate) fn release_keyring(&mut self) {
        self.keyring = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{KEYRING_PAUSE, Pause, Pauses};
    use crate::ports::SecretError;
    use pluton_domain::id::AccountId;
    use pluton_domain::time::Timestamp;

    #[test]
    fn pauses_double_up_to_a_limit() {
        let mut pause: Option<Pause> = None;
        let mut now = Timestamp(0);
        let mut lengths = Vec::new();
        for _ in 0..6 {
            let next = Pause::next(pause, now, KEYRING_PAUSE);
            lengths.push(next.length.as_secs() / 60);
            now = next.until;
            pause = Some(next);
        }

        assert_eq!(lengths, [5, 10, 20, 40, 60, 60]);
    }

    #[test]
    fn a_pause_holds_until_its_time_even_if_the_clock_goes_back() {
        let pause = Pause::next(None, Timestamp(100), KEYRING_PAUSE);

        assert!(pause.holds(Timestamp(100)));
        assert!(!pause.holds(Timestamp(400)));
        assert!(!pause.holds(Timestamp(0)));
    }

    #[test]
    fn a_success_does_not_lift_a_pause_in_force() {
        let mut pauses = Pauses::default();
        let account = AccountId(1);
        pauses.limit(account, Timestamp(0));
        pauses.keyring_failed(SecretError::Locked, Timestamp(0));

        pauses.account_worked(account, Timestamp(30));
        pauses.keyring_worked(Timestamp(30));
        pauses.limit(account, Timestamp(30));

        assert!(pauses.is_limited(account, Timestamp(59)));
        assert!(!pauses.is_limited(account, Timestamp(60)));
        assert_eq!(pauses.keyring(Timestamp(30)), Some(SecretError::Locked));
    }
}
