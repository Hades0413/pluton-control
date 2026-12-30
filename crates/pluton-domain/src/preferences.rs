//! Preferencias de la persona y estado del arranque con el sistema.

use std::ops::RangeInclusive;

use crate::account::is_owner_name;
use crate::ai::{
    AiProviderKind, AiSettings, MAX_OUTPUT_TOKENS, MAX_PRICE, MAX_TOKEN_LIMIT, MIN_OUTPUT_TOKENS,
    endpoint, is_model_name,
};
use crate::note::NoteSettings;
use crate::notice::{NoticeClass, QuietHours};

/// Tamaños de letra admitidos, en píxeles.
pub const FONT_SIZES: RangeInclusive<u8> = 12..=20;
pub const DEFAULT_FONT_SIZE: u8 = 14;
const MAX_FONT_NAME: usize = 100;
const MAX_HIDDEN_OWNERS: usize = 100;

/// Propietarios que la persona no quiere ver ni sincronizar. A diferencia de las exclusiones de `labels.toml`, sus
/// cuentas, tokens y caché se conservan.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HiddenOwners(pub Vec<String>);

impl HiddenOwners {
    /// GitHub no distingue mayúsculas en los propietarios.
    #[must_use]
    pub fn contains(&self, owner: &str) -> bool {
        self.0
            .iter()
            .any(|hidden| hidden.eq_ignore_ascii_case(owner))
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.0.len() <= MAX_HIDDEN_OWNERS && self.0.iter().all(|owner| is_owner_name(owner))
    }
}

/// Los avisos del escritorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticePreferences {
    pub enabled: bool,
    /// Clases que no se quieren.
    pub muted: Vec<NoticeClass>,
    /// Decir el repositorio: el aviso puede verse con la pantalla bloqueada.
    pub repo_names: bool,
    pub quiet: Option<QuietHours>,
}

impl Default for NoticePreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            muted: Vec::new(),
            repo_names: false,
            quiet: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Hades,
    Light,
    Dark,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    Spanish,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// El esquema de color que pide el escritorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
}

/// La aplicación de GitHub registrada. Solo identificadores públicos: nunca un secreto de cliente ni una clave.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitHubAppSettings {
    pub client_id: Option<String>,
    /// El nombre en la dirección de la aplicación, para enlazar a su instalación.
    pub slug: Option<String>,
}

/// Un *client ID* (`Iv1.…`, `Iv23…`) o un *slug*: letras, cifras, punto, guion y guion bajo.
#[must_use]
pub fn is_app_identifier(text: &str) -> bool {
    (1..=100).contains(&text.len())
        && !crate::account::looks_like_token(text)
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte))
}

/// Lo que se guarda en `config.toml`. Una fuente a `None` es la del sistema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub theme: Theme,
    pub language: Language,
    pub density: Density,
    pub font_size: u8,
    pub font_ui: Option<String>,
    pub font_mono: Option<String>,
    pub hidden_owners: HiddenOwners,
    /// Mirar una vez al día si hay una versión nueva.
    pub check_updates: bool,
    pub notices: NoticePreferences,
    /// El asistente de IA; apagado por defecto.
    pub ai: AiSettings,
    /// La nota semanal; sin carpeta y sin escribirse sola por defecto.
    pub note: NoteSettings,
    pub github_app: GitHubAppSettings,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            language: Language::default(),
            density: Density::default(),
            font_size: DEFAULT_FONT_SIZE,
            font_ui: None,
            font_mono: None,
            hidden_owners: HiddenOwners::default(),
            check_updates: true,
            notices: NoticePreferences::default(),
            ai: AiSettings::default(),
            note: NoteSettings::defaults(),
            github_app: GitHubAppSettings::default(),
        }
    }
}

/// Un cambio de una sola preferencia: así no se pisa lo que la persona haya editado a mano en las demás.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreferenceChange {
    Theme(Theme),
    Language(Language),
    Density(Density),
    FontSize(u8),
    FontUi(Option<String>),
    FontMono(Option<String>),
    HiddenOwners(HiddenOwners),
    CheckUpdates(bool),
    Notices(bool),
    /// La lista entera de clases calladas.
    MutedNotices(Vec<NoticeClass>),
    NoticeRepoNames(bool),
    QuietHours(Option<QuietHours>),
    AiEnabled(bool),
    AiProvider(AiProviderKind),
    /// Vacía: sin configurar.
    AiBaseUrl(String),
    AiModel(String),
    AiMaxOutputTokens(u32),
    AiDailyTokens(u64),
    AiMonthlyTokens(u64),
    AiInputPrice(Option<u64>),
    AiOutputPrice(Option<u64>),
    NoteAutomatic(bool),
    NoteFolder(String),
    NoteHidePrivate(bool),
}

impl PreferenceChange {
    /// Falso si el valor no se puede guardar.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::FontSize(size) => FONT_SIZES.contains(size),
            Self::FontUi(name) | Self::FontMono(name) => name.as_deref().is_none_or(is_font_name),
            Self::HiddenOwners(owners) => owners.is_valid(),
            Self::MutedNotices(muted) => muted.len() <= NoticeClass::ALL.len(),
            Self::QuietHours(quiet) => quiet.is_none_or(QuietHours::is_valid),
            Self::AiBaseUrl(base) => {
                base.is_empty() || endpoint(AiProviderKind::OpenAiCompatible, base).is_some()
            }
            Self::AiModel(model) => is_model_name(model),
            Self::AiMaxOutputTokens(tokens) => {
                (MIN_OUTPUT_TOKENS..=MAX_OUTPUT_TOKENS).contains(tokens)
            }
            Self::AiDailyTokens(tokens) | Self::AiMonthlyTokens(tokens) => {
                (1..=MAX_TOKEN_LIMIT).contains(tokens)
            }
            Self::AiInputPrice(price) | Self::AiOutputPrice(price) => {
                price.is_none_or(|price| price <= MAX_PRICE)
            }
            Self::NoteFolder(folder) => NoteSettings {
                folder: folder.clone(),
                ..NoteSettings::default()
            }
            .is_valid(),
            Self::AiEnabled(_)
            | Self::AiProvider(_)
            | Self::NoteAutomatic(_)
            | Self::NoteHidePrivate(_)
            | Self::Theme(_)
            | Self::Language(_)
            | Self::Density(_)
            | Self::CheckUpdates(_)
            | Self::Notices(_)
            | Self::NoticeRepoNames(_) => true,
        }
    }
}

/// Un nombre de familia que puede ir entre comillas en CSS.
#[must_use]
pub fn is_font_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_FONT_NAME
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\\'))
}

/// Qué pasa al iniciar sesión.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutostartMode {
    #[default]
    Off,
    /// Se abre con su ventana.
    Window,
    /// Se abre solo en la bandeja.
    Hidden,
}

/// Lo que dice el sistema sobre el arranque al iniciar sesión.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AutostartState {
    /// Se puede cambiar (hay dónde escribirlo y se sabe qué ejecutar).
    pub available: bool,
    pub mode: AutostartMode,
    /// Hay una entrada activa, pero abre otro ejecutable.
    pub other_executable: bool,
}

#[cfg(test)]
mod tests {
    use super::{PreferenceChange, is_font_name};

    #[test]
    fn rejects_sizes_and_font_names_out_of_bounds() {
        assert!(PreferenceChange::FontSize(12).is_valid());
        assert!(PreferenceChange::FontSize(20).is_valid());
        assert!(!PreferenceChange::FontSize(11).is_valid());
        assert!(!PreferenceChange::FontSize(21).is_valid());
        assert!(PreferenceChange::FontUi(None).is_valid());
        assert!(is_font_name("Example Sans"));
        for bad in ["", "  ", "a\"b", "a\\b", "a\nb", &"x".repeat(101)] {
            assert!(
                !PreferenceChange::FontMono(Some(bad.to_owned())).is_valid(),
                "{bad:?}"
            );
        }
    }
}
