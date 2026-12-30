//! La última versión publicada de la aplicación y su paquete. Nada se descarga sin que la persona lo pida.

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

/// Si `version` es posterior a `current`; lo que no sea `SemVer` no lo es.
#[must_use]
pub fn is_newer(version: &str, current: &str) -> bool {
    match (Version::parse(version), Version::parse(current)) {
        (Ok(found), Ok(current)) => found.cmp_precedence(&current).is_gt(),
        _ => false,
    }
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
        is_newer(&self.version, current)
    }
}

/// Tope del paquete que se descarga: el real no llega a la décima parte.
pub const MAX_PACKAGE: u64 = 200 * 1024 * 1024;
/// El archivo de sumas de cada publicación.
pub const SUMS_NAME: &str = "SHA256SUMS";

/// El nombre exacto del paquete de una versión para una arquitectura de Debian.
#[must_use]
pub fn package_name(version: &str, arch: &str) -> String {
    format!("pluton-control_{version}_{arch}.deb")
}

/// Un SHA-256 escrito en hexadecimal, en minúsculas; `None` si no lo es.
#[must_use]
pub fn sha256_hex(text: &str) -> Option<String> {
    (text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

/// La suma de `name` en un archivo con el formato de `sha256sum`. `None` si falta, está mal escrita o aparece con dos
/// valores distintos.
#[must_use]
pub fn listed_sha256(sums: &str, name: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for line in sums.lines() {
        let Some((hash, file)) = line.split_once([' ', '\t']) else {
            continue;
        };
        // El `*` marca el modo binario.
        let file = file.trim_start();
        if file.strip_prefix('*').unwrap_or(file) != name {
            continue;
        }
        let hash = sha256_hex(hash)?;
        if found.as_ref().is_some_and(|known| *known != hash) {
            return None;
        }
        found = Some(hash);
    }
    found
}

/// El paquete `.deb` publicado para una versión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub version: String,
    pub name: String,
    pub size: u64,
    /// Lo que la API dice del archivo (`digest`), si lo dice.
    pub digest: Option<String>,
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
    fn a_sum_must_be_the_one_of_that_exact_file() {
        let (one, two) = ("a".repeat(64), "b".repeat(64));
        let name = super::package_name("1.2.3", "amd64");
        assert_eq!(name, "pluton-control_1.2.3_amd64.deb");
        let sums = format!("{two}  other-{name}\n{}  {name}\n", one.to_uppercase());
        assert_eq!(super::listed_sha256(&sums, &name), Some(one.clone()));
        assert_eq!(
            super::listed_sha256(&format!("{one} *{name}"), &name),
            Some(one.clone())
        );
        for bad in [
            String::new(),
            format!("{two}  other-{name}"),
            format!("abc  {name}"),
            format!("{one}  {name}\n{two}  {name}"),
        ] {
            assert_eq!(super::listed_sha256(&bad, &name), None, "{bad}");
        }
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
