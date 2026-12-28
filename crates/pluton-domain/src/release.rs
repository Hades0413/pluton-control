//! La última versión publicada de la aplicación. Solo se mira: nada se descarga ni se instala.

use std::time::Duration;

use semver::Version;

use crate::link::GitHubUrl;
use crate::time::{Timestamp, days};

/// Cada cuánto se mira sin que nadie lo pida.
pub const CHECK_EVERY: Duration = days(1);
/// Tope, en caracteres, de las notas.
pub const MAX_NOTES: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Versión `SemVer`, sin la `v` de la etiqueta.
    pub version: String,
    pub published_at: Option<Timestamp>,
    pub notes: String,
    pub notes_truncated: bool,
    pub url: GitHubUrl,
}

/// La versión de una etiqueta `vX.Y.Z` o `X.Y.Z`; `None` si no lo es.
#[must_use]
pub fn tag_version(tag: &str) -> Option<String> {
    let text = tag.strip_prefix('v').unwrap_or(tag);
    Version::parse(text).ok().map(|_| text.to_owned())
}

impl Release {
    /// Si es posterior a `current`. Los metadatos de compilación no cuentan.
    #[must_use]
    pub fn is_newer_than(&self, current: &str) -> bool {
        match (Version::parse(&self.version), Version::parse(current)) {
            (Ok(found), Ok(current)) => found.cmp_precedence(&current).is_gt(),
            _ => false,
        }
    }
}

/// La última respuesta correcta: `latest` es `None` si no hay ninguna versión publicada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub at: Timestamp,
    pub latest: Option<Release>,
}

/// Lo que se recuerda entre arranques para no preguntar más de una vez al día.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateRecord {
    /// Último intento, saliera bien o no.
    pub attempted_at: Timestamp,
    pub checked: Option<Checked>,
}

impl UpdateRecord {
    /// Toca preguntar otra vez sin que nadie lo pida. Un intento «del futuro» (reloj atrasado) no bloquea.
    #[must_use]
    pub fn is_due(record: Option<&Self>, now: Timestamp) -> bool {
        record.is_none_or(|record| {
            now < record.attempted_at || now.since(record.attempted_at) >= CHECK_EVERY
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Release, UpdateRecord, tag_version};
    use crate::link::GitHubUrl;
    use crate::time::Timestamp;

    fn release(version: &str) -> Release {
        Release {
            version: version.to_owned(),
            published_at: None,
            notes: String::new(),
            notes_truncated: false,
            url: GitHubUrl::token_settings(),
        }
    }

    #[test]
    fn compares_versions_as_semver() {
        assert_eq!(tag_version("v1.2.3").as_deref(), Some("1.2.3"));
        assert_eq!(tag_version("latest"), None);
        assert!(release("0.10.0").is_newer_than("0.9.0"));
        assert!(release("1.0.0").is_newer_than("1.0.0-rc.1"));
        assert!(!release("1.0.0").is_newer_than("1.0.0"));
        assert!(!release("1.0.0+2").is_newer_than("1.0.0+1"));
        assert!(!release("0.1.0").is_newer_than("0.2.0"));
        assert!(!release("broken").is_newer_than("0.1.0"));
    }

    #[test]
    fn asks_at_most_once_a_day() {
        let record = UpdateRecord {
            attempted_at: Timestamp(100_000),
            checked: None,
        };
        assert!(UpdateRecord::is_due(None, Timestamp(0)));
        assert!(!UpdateRecord::is_due(
            Some(&record),
            Timestamp(100_000 + 86_399)
        ));
        assert!(UpdateRecord::is_due(
            Some(&record),
            Timestamp(100_000 + 86_400)
        ));
        assert!(UpdateRecord::is_due(Some(&record), Timestamp(99_999)));
    }
}
