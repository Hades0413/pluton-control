use pluton_domain::release::Checked;
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "UpdateResult")]
pub enum UpdateResultDto {
    /// Nunca se ha podido comprobar.
    NotChecked,
    /// No hay ninguna versión publicada.
    NoReleases,
    UpToDate,
    Available {
        version: String,
        #[ts(type = "number | null")]
        published_at: Option<i64>,
        /// Texto plano, no HTML.
        notes: String,
        notes_truncated: bool,
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "UpdateStatus")]
pub struct UpdateStatusDto {
    pub current_version: String,
    /// La preferencia `checkUpdates`.
    pub automatic: bool,
    /// Última comprobación que respondió.
    #[ts(type = "number | null")]
    pub checked_at: Option<i64>,
    pub result: UpdateResultDto,
}

impl UpdateStatusDto {
    #[must_use]
    pub fn new(current_version: &str, automatic: bool, checked: Option<Checked>) -> Self {
        let checked_at = checked.as_ref().map(|checked| checked.at.0);
        let result = match checked.map(|checked| checked.latest) {
            None => UpdateResultDto::NotChecked,
            Some(None) => UpdateResultDto::NoReleases,
            Some(Some(release)) if release.is_newer_than(current_version) => {
                UpdateResultDto::Available {
                    version: release.version,
                    published_at: release.published_at.map(|at| at.0),
                    notes: release.notes,
                    notes_truncated: release.notes_truncated,
                    url: release.url.into_string(),
                }
            }
            Some(Some(_)) => UpdateResultDto::UpToDate,
        };
        Self {
            current_version: current_version.to_owned(),
            automatic,
            checked_at,
            result,
        }
    }
}

/// Qué se puede hacer con la actualización en esta instalación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "UpdateInstall")]
pub struct UpdateInstallDto {
    /// Se instaló desde el `.deb`: se puede descargar y abrir el nuevo.
    pub supported: bool,
    pub downloading: bool,
    pub ready: Option<ReadyUpdateDto>,
}

/// Un paquete descargado y comprobado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ReadyUpdate")]
pub struct ReadyUpdateDto {
    pub version: String,
    /// Dónde está, con `~` por la carpeta personal.
    pub path: String,
    pub sha256: String,
}

/// Bytes recibidos de los que ocupa el paquete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "DownloadProgress")]
pub struct DownloadProgressDto {
    pub received: u32,
    pub total: u32,
}
