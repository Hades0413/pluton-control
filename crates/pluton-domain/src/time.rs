//! Instantes. La hora actual siempre llega de fuera.

use std::time::Duration;

/// Segundos desde la época Unix, en UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// Tiempo transcurrido desde `earlier`; cero si `earlier` es posterior (relojes desajustados).
    #[must_use]
    pub fn since(self, earlier: Self) -> Duration {
        Duration::from_secs(u64::try_from(self.0.saturating_sub(earlier.0)).unwrap_or(0))
    }
}

/// Duración de `days` días.
#[must_use]
pub const fn days(days: u64) -> Duration {
    Duration::from_hours(days * 24)
}

#[cfg(test)]
mod tests {
    use super::{Timestamp, days};
    use std::time::Duration;

    #[test]
    fn measures_the_elapsed_time() {
        assert_eq!(Timestamp(70).since(Timestamp(10)), Duration::from_mins(1));
    }

    #[test]
    fn never_goes_negative() {
        assert_eq!(Timestamp(10).since(Timestamp(70)), Duration::ZERO);
        assert_eq!(
            Timestamp(i64::MIN).since(Timestamp(i64::MAX)),
            Duration::ZERO
        );
    }

    #[test]
    fn converts_days() {
        assert_eq!(days(2), Duration::from_hours(48));
    }
}
