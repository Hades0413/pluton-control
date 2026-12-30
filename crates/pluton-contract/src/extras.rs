//! «Tendencias», los temas propios y «Mi PC».

use std::collections::BTreeMap;

use pluton_domain::pc::PcStatus;
use pluton_domain::theme::{CustomTheme, ThemeBase, ThemeDraft, ThemeProblem};
use pluton_domain::trend::{Measure, Snapshot, TREND_DAYS};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "AlertTrend")]
pub struct AlertTrendDto {
    pub critical: u32,
    pub high: u32,
    pub medium: u32,
    pub low: u32,
    pub counted: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TrendCount")]
pub struct TrendCountDto {
    pub value: u32,
    pub counted: u32,
    pub total: u32,
}

impl From<Measure<u32>> for TrendCountDto {
    fn from(measure: Measure<u32>) -> Self {
        Self {
            value: measure.value,
            counted: measure.counted,
            total: measure.total,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "TrendDay")]
pub struct TrendDayDto {
    /// Días desde 1970 en la hora local.
    pub day: i32,
    /// Respecto al día anotado antes, ha cambiado lo que se cuenta.
    pub scope_changed: bool,
    pub alerts: Option<AlertTrendDto>,
    pub pull_requests: Option<TrendCountDto>,
    pub broken: Option<TrendCountDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Trends")]
pub struct TrendsDto {
    pub today: i32,
    pub retention_days: u32,
    /// Solo los días con algún dato, del más antiguo al más reciente.
    pub days: Vec<TrendDayDto>,
}

impl TrendsDto {
    #[must_use]
    pub fn new(today: i32, history: &[Snapshot]) -> Self {
        let mut previous = None;
        let days = history
            .iter()
            .map(|taken| {
                let changed = previous.is_some_and(|scope| scope != taken.scope);
                previous = Some(taken.scope);
                TrendDayDto {
                    day: taken.day,
                    scope_changed: changed,
                    alerts: taken.alerts.map(|found| AlertTrendDto {
                        critical: found.value.critical,
                        high: found.value.high,
                        medium: found.value.medium,
                        low: found.value.low,
                        counted: found.counted,
                        total: found.total,
                    }),
                    pull_requests: taken.pull_requests.map(Into::into),
                    broken: taken.broken.map(Into::into),
                }
            })
            .collect();
        Self {
            today,
            retention_days: u32::try_from(TREND_DAYS).unwrap_or(u32::MAX),
            days,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ThemeBase")]
pub enum ThemeBaseDto {
    Dark,
    Light,
}

/// Los colores de un tema que ha pasado las comprobaciones; al exportar, los que se ven ahora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "ThemeColors")]
pub struct ThemeColorsDto {
    pub name: String,
    pub base: ThemeBaseDto,
    /// Nombre del color (sin `--color-`) y `#rrggbb`.
    pub colors: BTreeMap<String, String>,
}

impl From<&CustomTheme> for ThemeColorsDto {
    fn from(theme: &CustomTheme) -> Self {
        Self {
            name: theme.name.clone(),
            base: match theme.base {
                ThemeBase::Dark => ThemeBaseDto::Dark,
                ThemeBase::Light => ThemeBaseDto::Light,
            },
            colors: theme
                .colors()
                .map(|(token, color)| (token.to_owned(), color.hex()))
                .collect(),
        }
    }
}

impl From<ThemeColorsDto> for ThemeDraft {
    fn from(theme: ThemeColorsDto) -> Self {
        Self {
            name: Some(theme.name),
            base: Some(
                match theme.base {
                    ThemeBaseDto::Dark => "dark",
                    ThemeBaseDto::Light => "light",
                }
                .to_owned(),
            ),
            colors: theme
                .colors
                .into_iter()
                .map(|(token, color)| (token, Some(color)))
                .collect(),
            unknown: Vec::new(),
        }
    }
}

/// Por qué no se aplica un tema. `key` y los nombres de color son los del archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename = "ThemeProblem")]
pub enum ThemeProblemDto {
    Unreadable,
    TooLarge,
    FileName,
    Syntax {
        line: Option<u32>,
    },
    UnknownKey {
        key: String,
    },
    MissingColor {
        key: String,
    },
    BadColor {
        key: String,
    },
    BadName,
    BadBase,
    /// Contrastes multiplicados por 100.
    Contrast {
        foreground: String,
        background: String,
        ratio: u16,
        required: u16,
    },
}

impl From<ThemeProblem> for ThemeProblemDto {
    fn from(problem: ThemeProblem) -> Self {
        match problem {
            ThemeProblem::Unreadable => Self::Unreadable,
            ThemeProblem::TooLarge => Self::TooLarge,
            ThemeProblem::FileName => Self::FileName,
            ThemeProblem::Syntax { line } => Self::Syntax { line },
            ThemeProblem::UnknownKey(key) => Self::UnknownKey { key },
            ThemeProblem::MissingColor(key) => Self::MissingColor {
                key: key.to_owned(),
            },
            ThemeProblem::BadColor(key) => Self::BadColor {
                key: key.to_owned(),
            },
            ThemeProblem::BadName => Self::BadName,
            ThemeProblem::BadBase => Self::BadBase,
            ThemeProblem::Contrast {
                foreground,
                background,
                ratio,
                required,
            } => Self::Contrast {
                foreground: foreground.to_owned(),
                background: background.to_owned(),
                ratio,
                required,
            },
        }
    }
}

/// Un archivo de la carpeta de temas: con colores si vale y con sus problemas si no.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ThemeEntry")]
pub struct ThemeEntryDto {
    pub id: String,
    pub theme: Option<ThemeColorsDto>,
    pub problems: Vec<ThemeProblemDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ThemeCatalog")]
pub struct ThemeCatalogDto {
    /// La carpeta, sin la ruta de la carpeta personal.
    pub folder: Option<String>,
    pub themes: Vec<ThemeEntryDto>,
}

/// Cómo acabó importar o exportar: el archivo creado, o los problemas y nada escrito.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ThemeSaved")]
pub struct ThemeSavedDto {
    pub id: Option<String>,
    pub problems: Vec<ThemeProblemDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "PcDisk")]
pub struct PcDiskDto {
    pub mount: String,
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub available: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "PcMemory")]
pub struct PcMemoryDto {
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub available: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PcUpdates")]
pub struct PcUpdatesDto {
    pub lines: Vec<String>,
    #[ts(type = "number | null")]
    pub written_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PcStatus")]
pub struct PcStatusDto {
    pub disks: Vec<PcDiskDto>,
    pub memory: Option<PcMemoryDto>,
    #[ts(type = "number | null")]
    pub uptime_secs: Option<u64>,
    pub reboot_required: Option<bool>,
    pub updates: Option<PcUpdatesDto>,
}

impl From<PcStatus> for PcStatusDto {
    fn from(status: PcStatus) -> Self {
        Self {
            disks: status
                .disks
                .into_iter()
                .map(|disk| PcDiskDto {
                    mount: disk.mount,
                    total: disk.total,
                    available: disk.available,
                })
                .collect(),
            memory: status.memory.map(|memory| PcMemoryDto {
                total: memory.total,
                available: memory.available,
            }),
            uptime_secs: status.uptime_secs,
            reboot_required: status.reboot_required,
            updates: status.updates.map(|updates| PcUpdatesDto {
                lines: updates.lines,
                written_at: updates.written_at.map(|at| at.0),
            }),
        }
    }
}

/// `status` es `null` con la ventana oculta: entonces no se mira nada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "PcReport")]
pub struct PcReportDto {
    pub enabled: bool,
    pub status: Option<PcStatusDto>,
}
