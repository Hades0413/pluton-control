//! Repositorios que quizá convenga archivar. Solo es una sugerencia: la decisión se toma en GitHub.

use crate::time::{Timestamp, days};

/// Meses sin actividad que se ofrecen, y el de partida.
pub const MONTH_CHOICES: [u16; 4] = [3, 6, 12, 24];
pub const DEFAULT_MONTHS: u16 = 6;
/// Para contar meses se usan 30 días.
const MONTH_DAYS: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveReason {
    /// Sin cambios desde hace tantos meses (enteros).
    Inactive { months: u32 },
    /// Sin PR abiertos.
    NoPullRequests,
    /// Sin ninguna ejecución de CI.
    NoCi,
    /// Con alertas abiertas que nadie está atendiendo: archivarlo, o arreglarlas antes.
    OpenAlerts { count: u32 },
}

/// Lo que se sabe de un repositorio. `None`: no se sabe, y no cuenta como motivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Activity {
    pub archived: bool,
    pub last_activity: Option<Timestamp>,
    pub open_pull_requests: Option<u32>,
    pub has_runs: Option<bool>,
    pub open_alerts: u32,
}

/// Los motivos para proponer archivarlo; vacío si no se propone. Sin inactividad no se propone nada.
#[must_use]
pub fn archive_reasons(activity: &Activity, months: u16, now: Timestamp) -> Vec<ArchiveReason> {
    let Some(last) = activity.last_activity else {
        return Vec::new();
    };
    let idle = now.since(last);
    if activity.archived || idle < days(u64::from(months) * MONTH_DAYS) {
        return Vec::new();
    }
    let whole = idle.as_secs() / days(MONTH_DAYS).as_secs();
    let mut reasons = vec![ArchiveReason::Inactive {
        months: u32::try_from(whole).unwrap_or(u32::MAX),
    }];
    if activity.open_pull_requests == Some(0) {
        reasons.push(ArchiveReason::NoPullRequests);
    }
    if activity.has_runs == Some(false) {
        reasons.push(ArchiveReason::NoCi);
    }
    if activity.open_alerts > 0 {
        reasons.push(ArchiveReason::OpenAlerts {
            count: activity.open_alerts,
        });
    }
    reasons
}

#[cfg(test)]
mod tests {
    use super::{Activity, ArchiveReason, archive_reasons};
    use crate::time::Timestamp;

    const DAY: i64 = 86_400;
    const NOW: Timestamp = Timestamp(2000 * DAY);

    fn idle(days: i64) -> Activity {
        Activity {
            archived: false,
            last_activity: Some(Timestamp(NOW.0 - days * DAY)),
            open_pull_requests: Some(0),
            has_runs: Some(false),
            open_alerts: 2,
        }
    }

    #[test]
    fn proposes_only_what_has_been_idle_for_the_chosen_months() {
        assert_eq!(archive_reasons(&idle(179), 6, NOW), []);
        assert_eq!(
            archive_reasons(&idle(180), 6, NOW),
            [
                ArchiveReason::Inactive { months: 6 },
                ArchiveReason::NoPullRequests,
                ArchiveReason::NoCi,
                ArchiveReason::OpenAlerts { count: 2 },
            ]
        );
        assert_eq!(archive_reasons(&idle(180), 12, NOW), []);
    }

    #[test]
    fn what_is_not_known_is_not_a_reason() {
        let unknown = Activity {
            open_pull_requests: None,
            has_runs: None,
            open_alerts: 0,
            ..idle(400)
        };
        assert_eq!(
            archive_reasons(&unknown, 6, NOW),
            [ArchiveReason::Inactive { months: 13 }]
        );
        let undated = Activity {
            last_activity: None,
            ..idle(400)
        };
        assert_eq!(archive_reasons(&undated, 6, NOW), []);
        let archived = Activity {
            archived: true,
            ..idle(400)
        };
        assert_eq!(archive_reasons(&archived, 6, NOW), []);
    }
}
