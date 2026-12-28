//! El reloj real, que comparten la app de escritorio y la CLI.

use std::time::{SystemTime, UNIX_EPOCH};

use pluton_application::ports::Clock;
use pluton_domain::time::Timestamp;

/// La hora del sistema.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        // Un reloj anterior a 1970 cuenta como 0.
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        Timestamp(i64::try_from(secs).unwrap_or(i64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::SystemClock;
    use pluton_application::ports::Clock;

    #[test]
    fn tells_the_current_time() {
        assert!(SystemClock.now().0 > 1_700_000_000);
    }
}
