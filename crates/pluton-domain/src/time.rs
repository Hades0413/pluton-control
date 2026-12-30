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

/// Días enteros desde 1970-01-01, en UTC.
#[must_use]
pub const fn day_number(at: Timestamp) -> i64 {
    at.0.div_euclid(86_400)
}

/// Año y mes (1 a 12) de un día contado desde 1970-01-01, en el calendario gregoriano.
#[must_use]
pub const fn year_month(day: i64) -> (i64, i64) {
    // Algoritmo de «civil_from_days»: eras de 400 años que empiezan el 1 de marzo.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (month <= 2) as i64, month)
}

/// Una semana ISO 8601: empieza en lunes y es del año de su jueves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IsoWeek {
    pub year: i64,
    pub week: u8,
}

impl IsoWeek {
    #[must_use]
    pub fn of(at: Timestamp) -> Self {
        let day = day_number(at);
        // El 1970-01-01 fue jueves.
        let thursday = day - (day + 3).rem_euclid(7) + 3;
        let year = year_month(thursday).0;
        // Primer día de ese año: se retrocede desde el jueves hasta cambiar de año.
        let mut first = thursday;
        while year_month(first - 7).0 == year {
            first -= 7;
        }
        let week = u8::try_from((thursday - first) / 7 + 1).unwrap_or(1);
        Self { year, week }
    }

    /// La semana anterior a la de `at`.
    #[must_use]
    pub fn before(at: Timestamp) -> Self {
        Self::of(Timestamp(at.0.saturating_sub(7 * 86_400)))
    }
}

impl std::fmt::Display for IsoWeek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-W{:02}", self.year, self.week)
    }
}

#[cfg(test)]
mod calendar_tests {
    use super::{IsoWeek, Timestamp, day_number, year_month};

    fn week(day: i64) -> String {
        IsoWeek::of(Timestamp(day * 86_400)).to_string()
    }

    #[test]
    fn knows_months_and_iso_weeks() {
        // 2026-12-28 es el día 20815 y abre la semana 53.
        assert_eq!(
            year_month(day_number(Timestamp(20_815 * 86_400))),
            (2026, 12)
        );
        assert_eq!(week(20_815), "2026-W53");
        assert_eq!(week(20_814), "2026-W52");
        // El 2027-01-01, viernes, aún es de 2026; el lunes 4 abre 2027.
        assert_eq!(week(20_819), "2026-W53");
        assert_eq!(week(20_822), "2027-W01");
        assert_eq!(week(0), "1970-W01");
        assert_eq!(
            IsoWeek::before(Timestamp(20_822 * 86_400)).to_string(),
            "2026-W53"
        );
        // Febrero bisiesto.
        assert_eq!(year_month(19_782), (2024, 2));
        assert_eq!(year_month(19_783), (2024, 3));
    }
}
