//! Alertas de seguridad. El valor de un secreto filtrado no tiene dónde guardarse.

use crate::id::RepoId;
use crate::link::GitHubUrl;
use crate::repo::AlertCounts;
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertState {
    Open,
    Dismissed,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertKind {
    Dependabot {
        severity: Severity,
        summary: String,
        /// El paquete afectado; vacío si no se sabe.
        package: String,
    },
    /// `secret_type` es el nombre del tipo de secreto, nunca su valor.
    SecretScanning {
        secret_type: String,
        /// Archivo de la primera ubicación, si GitHub lo da.
        path: Option<String>,
        /// Su línea; solo si hay `path`.
        line: Option<u32>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub repo_id: RepoId,
    /// Número de la alerta dentro de su repositorio y clase.
    pub number: u32,
    pub kind: AlertKind,
    pub state: AlertState,
    pub url: GitHubUrl,
    pub created_at: Timestamp,
}

impl AlertCounts {
    /// Cuenta las alertas de Dependabot abiertas.
    #[must_use]
    pub fn of_open<'a>(alerts: impl IntoIterator<Item = &'a Alert>) -> Self {
        let mut counts = Self::default();
        for alert in alerts {
            if let (AlertState::Open, AlertKind::Dependabot { severity, .. }) =
                (alert.state, &alert.kind)
            {
                let slot = match severity {
                    Severity::Low => &mut counts.low,
                    Severity::Medium => &mut counts.medium,
                    Severity::High => &mut counts.high,
                    Severity::Critical => &mut counts.critical,
                };
                *slot = slot.saturating_add(1);
            }
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::{Alert, AlertKind, AlertState, Severity};
    use crate::id::RepoId;
    use crate::link::GitHubUrl;
    use crate::repo::AlertCounts;
    use crate::time::Timestamp;

    fn alert(state: AlertState, kind: AlertKind) -> Alert {
        Alert {
            repo_id: RepoId(1),
            number: 1,
            kind,
            state,
            url: GitHubUrl::token_settings(),
            created_at: Timestamp(0),
        }
    }

    fn dependabot(severity: Severity) -> AlertKind {
        AlertKind::Dependabot {
            severity,
            summary: "example".to_owned(),
            package: "example".to_owned(),
        }
    }

    #[test]
    fn counts_open_dependency_alerts_by_severity() {
        let alerts = [
            alert(AlertState::Open, dependabot(Severity::Low)),
            alert(AlertState::Open, dependabot(Severity::Medium)),
            alert(AlertState::Open, dependabot(Severity::High)),
            alert(AlertState::Open, dependabot(Severity::Critical)),
            alert(AlertState::Open, dependabot(Severity::Critical)),
            alert(AlertState::Fixed, dependabot(Severity::Critical)),
            alert(AlertState::Dismissed, dependabot(Severity::Low)),
            alert(
                AlertState::Open,
                AlertKind::SecretScanning {
                    secret_type: "example".to_owned(),
                    path: None,
                    line: None,
                },
            ),
        ];

        assert_eq!(
            AlertCounts::of_open(&alerts),
            AlertCounts {
                low: 1,
                medium: 1,
                high: 1,
                critical: 2
            }
        );
    }
}
