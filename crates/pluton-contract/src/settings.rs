//! Preferencias, problemas de la configuración y arranque con el sistema.

use std::collections::BTreeMap;

use pluton_domain::config::{ConfigFile, ConfigProblem, ProblemKind};
use pluton_domain::interface::{InterfaceSettings, Module, SavedView, ViewScreen};
use pluton_domain::labels::{LabelRules, Scope};
use pluton_domain::notice::{NoticeClass, QuietHours};
use pluton_domain::preferences::{
    AutostartMode, AutostartState, ColorScheme, Density, HiddenOwners, Language, NoticePreferences,
    PreferenceChange, Preferences, Theme,
};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assistant::AiProviderDto;
use crate::repo::LabelDto;

/// Enumeración que viaja en los dos sentidos.
macro_rules! two_way_enum {
    ($(#[$doc:meta])* $dto:ident as $ts:literal of $domain:ident { $($variant:ident => $wire:literal),+ }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
        #[ts(export, rename = $ts)]
        pub enum $dto {
            $(#[serde(rename = $wire)] $variant),+
        }

        impl From<$domain> for $dto {
            fn from(value: $domain) -> Self {
                match value {
                    $($domain::$variant => Self::$variant),+
                }
            }
        }

        impl From<$dto> for $domain {
            fn from(value: $dto) -> Self {
                match value {
                    $($dto::$variant => Self::$variant),+
                }
            }
        }
    };
}

two_way_enum!(ThemeDto as "Theme" of Theme {
    Hades => "hades", Light => "light", Dark => "dark", System => "system"
});
two_way_enum!(LanguageDto as "Language" of Language { Spanish => "es", English => "en" });
two_way_enum!(DensityDto as "Density" of Density {
    Comfortable => "comfortable", Compact => "compact"
});
two_way_enum!(ColorSchemeDto as "ColorScheme" of ColorScheme { Light => "light", Dark => "dark" });

mirror_enum!(AutostartModeDto as "AutostartMode" from AutostartMode { Off, Window, Hidden });
mirror_enum!(ConfigFileDto as "ConfigFile" from ConfigFile { Preferences, Labels });
mirror_enum!(ProblemKindDto as "ProblemKind" from ProblemKind {
    Unreadable, Disappeared, Syntax, UnknownKey, InvalidValue
});

two_way_enum!(NoticeClassDto as "NoticeClass" of NoticeClass {
    LeakedSecret => "leakedSecret", CriticalAlert => "criticalAlert", BrokenCi => "brokenCi",
    FailedDeployment => "failedDeployment", Token => "token"
});

two_way_enum!(ModuleDto as "Module" of Module {
    Today => "today", Repos => "repos", Ci => "ci", Pulls => "pulls", Calendar => "calendar", Trends => "trends",
    Git => "git", Assistant => "assistant", Pc => "pc", Guide => "guide", Settings => "settings"
});
two_way_enum!(ViewScreenDto as "ViewScreen" of ViewScreen { Today => "today", Repos => "repos" });

/// Unos filtros con nombre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "SavedView")]
pub struct SavedViewDto {
    pub name: String,
    pub screen: ViewScreenDto,
    pub filters: BTreeMap<String, String>,
}

impl From<SavedViewDto> for SavedView {
    fn from(view: SavedViewDto) -> Self {
        Self {
            name: view.name,
            screen: view.screen.into(),
            filters: view.filters,
        }
    }
}

impl From<SavedView> for SavedViewDto {
    fn from(view: SavedView) -> Self {
        Self {
            name: view.name,
            screen: view.screen.into(),
            filters: view.filters,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "InterfacePreferences")]
pub struct InterfaceDto {
    /// Vacío: todos.
    pub selected_owner: String,
    pub page_size: u8,
    pub show_help: bool,
    /// Preguntar también por las dependencias cada vez que se sube.
    pub review_dependencies: bool,
    /// Actuar en GitHub también en lo etiquetado como de trabajo o de cliente.
    pub act_on_labeled: bool,
    pub start_screen: ModuleDto,
    pub module_order: Vec<ModuleDto>,
    pub hidden_modules: Vec<ModuleDto>,
    pub views: Vec<SavedViewDto>,
}

impl From<InterfaceSettings> for InterfaceDto {
    fn from(interface: InterfaceSettings) -> Self {
        Self {
            selected_owner: interface.selected_owner,
            page_size: interface.page_size,
            show_help: interface.show_help,
            review_dependencies: interface.review_dependencies,
            act_on_labeled: interface.act_on_labeled,
            start_screen: interface.start_screen.into(),
            module_order: interface.module_order.into_iter().map(Into::into).collect(),
            hidden_modules: interface
                .hidden_modules
                .into_iter()
                .map(Into::into)
                .collect(),
            views: interface.views.into_iter().map(Into::into).collect(),
        }
    }
}

/// Minutos desde la medianoche local; puede cruzarla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "QuietHours")]
pub struct QuietHoursDto {
    pub from: u16,
    pub to: u16,
}

impl From<QuietHoursDto> for QuietHours {
    fn from(hours: QuietHoursDto) -> Self {
        Self {
            from: hours.from,
            to: hours.to,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NoticePreferences")]
pub struct NoticePreferencesDto {
    pub enabled: bool,
    /// Clases que no se avisan.
    pub muted: Vec<NoticeClassDto>,
    pub repo_names: bool,
    pub quiet: Option<QuietHoursDto>,
}

impl From<NoticePreferences> for NoticePreferencesDto {
    fn from(notices: NoticePreferences) -> Self {
        Self {
            enabled: notices.enabled,
            muted: notices.muted.into_iter().map(Into::into).collect(),
            repo_names: notices.repo_names,
            quiet: notices.quiet.map(|hours| QuietHoursDto {
                from: hours.from,
                to: hours.to,
            }),
        }
    }
}

/// Un propietario (`repo` a `null`) o un repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "Scope")]
pub struct ScopeDto {
    pub owner: String,
    pub repo: Option<String>,
}

impl From<&Scope> for ScopeDto {
    fn from(scope: &Scope) -> Self {
        match scope {
            Scope::Owner(owner) => Self {
                owner: owner.clone(),
                repo: None,
            },
            Scope::Repo { owner, name } => Self {
                owner: owner.clone(),
                repo: Some(name.clone()),
            },
        }
    }
}

impl From<ScopeDto> for Scope {
    fn from(scope: ScopeDto) -> Self {
        match scope.repo {
            Some(name) => Self::Repo {
                owner: scope.owner,
                name,
            },
            None => Self::Owner(scope.owner),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "LabelEntry")]
pub struct LabelEntryDto {
    pub scope: ScopeDto,
    pub label: LabelDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "LabelRules")]
pub struct LabelRulesDto {
    pub excluded: Vec<ScopeDto>,
    pub labels: Vec<LabelEntryDto>,
}

impl From<&LabelRules> for LabelRulesDto {
    fn from(rules: &LabelRules) -> Self {
        Self {
            excluded: rules.excluded.iter().map(Into::into).collect(),
            labels: rules
                .labels
                .iter()
                .map(|(scope, label)| LabelEntryDto {
                    scope: scope.into(),
                    label: (*label).into(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Preferences")]
pub struct PreferencesDto {
    pub theme: ThemeDto,
    pub language: LanguageDto,
    pub density: DensityDto,
    pub font_size: u8,
    /// `null` es la fuente del sistema.
    pub font_ui: Option<String>,
    pub font_mono: Option<String>,
    /// Propietarios ocultos.
    pub hidden_owners: Vec<String>,
    /// El tema propio elegido; sus colores mandan sobre `theme` mientras valga.
    pub custom_theme: Option<String>,
    /// «Mi PC»: apagado por defecto.
    pub my_pc: bool,
    /// Mirar una vez al día si hay una versión nueva.
    pub check_updates: bool,
    pub notices: NoticePreferencesDto,
    /// Lo que la interfaz recuerda.
    pub interface: InterfaceDto,
}

impl From<Preferences> for PreferencesDto {
    fn from(preferences: Preferences) -> Self {
        Self {
            theme: preferences.theme.into(),
            language: preferences.language.into(),
            density: preferences.density.into(),
            font_size: preferences.font_size,
            font_ui: preferences.font_ui,
            font_mono: preferences.font_mono,
            hidden_owners: preferences.hidden_owners.0,
            custom_theme: preferences.custom_theme,
            my_pc: preferences.my_pc,
            check_updates: preferences.check_updates,
            notices: preferences.notices.into(),
            interface: preferences.interface.into(),
        }
    }
}

/// Un cambio desde Ajustes. Quien lo recibe comprueba los límites.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "key", content = "value", rename_all = "camelCase")]
#[ts(export, rename = "PreferenceChange")]
pub enum PreferenceChangeDto {
    Theme(ThemeDto),
    Language(LanguageDto),
    Density(DensityDto),
    FontSize(u8),
    FontUi(Option<String>),
    FontMono(Option<String>),
    /// La lista entera: sustituye a la anterior.
    HiddenOwners(Vec<String>),
    CustomTheme(Option<String>),
    MyPc(bool),
    CheckUpdates(bool),
    Notices(bool),
    /// La lista entera: sustituye a la anterior.
    MutedNotices(Vec<NoticeClassDto>),
    NoticeRepoNames(bool),
    QuietHours(Option<QuietHoursDto>),
    AiEnabled(bool),
    AiProvider(AiProviderDto),
    AiBaseUrl(String),
    AiModel(String),
    AiMaxOutputTokens(u32),
    AiDailyTokens(u32),
    AiMonthlyTokens(u32),
    /// Microdólares por millón de tokens; `null` es sin precio.
    AiInputPrice(Option<u32>),
    AiOutputPrice(Option<u32>),
    NoteAutomatic(bool),
    NoteFolder(String),
    NoteHidePrivate(bool),
    SelectedOwner(String),
    PageSize(u8),
    ShowHelp(bool),
    ReviewDependencies(bool),
    ActOnLabeled(bool),
    StartScreen(ModuleDto),
    /// La lista entera: sustituye a la anterior.
    ModuleOrder(Vec<ModuleDto>),
    /// La lista entera: sustituye a la anterior.
    HiddenModules(Vec<ModuleDto>),
    /// La lista entera: sustituye a la anterior.
    SavedViews(Vec<SavedViewDto>),
}

impl From<PreferenceChangeDto> for PreferenceChange {
    fn from(change: PreferenceChangeDto) -> Self {
        match change {
            PreferenceChangeDto::Theme(theme) => Self::Theme(theme.into()),
            PreferenceChangeDto::Language(language) => Self::Language(language.into()),
            PreferenceChangeDto::Density(density) => Self::Density(density.into()),
            PreferenceChangeDto::FontSize(size) => Self::FontSize(size),
            PreferenceChangeDto::FontUi(name) => Self::FontUi(name),
            PreferenceChangeDto::FontMono(name) => Self::FontMono(name),
            PreferenceChangeDto::HiddenOwners(owners) => Self::HiddenOwners(HiddenOwners(owners)),
            PreferenceChangeDto::CustomTheme(id) => Self::CustomTheme(id),
            PreferenceChangeDto::MyPc(enabled) => Self::MyPc(enabled),
            PreferenceChangeDto::CheckUpdates(check) => Self::CheckUpdates(check),
            PreferenceChangeDto::Notices(enabled) => Self::Notices(enabled),
            PreferenceChangeDto::MutedNotices(muted) => {
                Self::MutedNotices(muted.into_iter().map(Into::into).collect())
            }
            PreferenceChangeDto::NoticeRepoNames(names) => Self::NoticeRepoNames(names),
            PreferenceChangeDto::QuietHours(quiet) => Self::QuietHours(quiet.map(Into::into)),
            PreferenceChangeDto::AiEnabled(enabled) => Self::AiEnabled(enabled),
            PreferenceChangeDto::AiProvider(provider) => Self::AiProvider(provider.into()),
            PreferenceChangeDto::AiBaseUrl(base) => Self::AiBaseUrl(base),
            PreferenceChangeDto::AiModel(model) => Self::AiModel(model),
            PreferenceChangeDto::AiMaxOutputTokens(tokens) => Self::AiMaxOutputTokens(tokens),
            PreferenceChangeDto::AiDailyTokens(tokens) => Self::AiDailyTokens(tokens.into()),
            PreferenceChangeDto::AiMonthlyTokens(tokens) => Self::AiMonthlyTokens(tokens.into()),
            PreferenceChangeDto::AiInputPrice(price) => Self::AiInputPrice(price.map(Into::into)),
            PreferenceChangeDto::AiOutputPrice(price) => Self::AiOutputPrice(price.map(Into::into)),
            PreferenceChangeDto::NoteAutomatic(automatic) => Self::NoteAutomatic(automatic),
            PreferenceChangeDto::NoteFolder(folder) => Self::NoteFolder(folder),
            PreferenceChangeDto::NoteHidePrivate(hide) => Self::NoteHidePrivate(hide),
            PreferenceChangeDto::SelectedOwner(owner) => Self::SelectedOwner(owner),
            PreferenceChangeDto::PageSize(size) => Self::PageSize(size),
            PreferenceChangeDto::ShowHelp(show) => Self::ShowHelp(show),
            PreferenceChangeDto::ReviewDependencies(on) => Self::ReviewDependencies(on),
            PreferenceChangeDto::ActOnLabeled(on) => Self::ActOnLabeled(on),
            PreferenceChangeDto::StartScreen(screen) => Self::StartScreen(screen.into()),
            PreferenceChangeDto::ModuleOrder(order) => {
                Self::ModuleOrder(order.into_iter().map(Into::into).collect())
            }
            PreferenceChangeDto::HiddenModules(hidden) => {
                Self::HiddenModules(hidden.into_iter().map(Into::into).collect())
            }
            PreferenceChangeDto::SavedViews(views) => {
                Self::SavedViews(views.into_iter().map(Into::into).collect())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ConfigProblem")]
pub struct ConfigProblemDto {
    pub file: ConfigFileDto,
    pub kind: ProblemKindDto,
    pub line: Option<u32>,
    /// Puede ser un nombre privado: solo se enseña.
    pub key: Option<String>,
}

impl From<ConfigProblem> for ConfigProblemDto {
    fn from(problem: ConfigProblem) -> Self {
        Self {
            file: problem.file.into(),
            kind: problem.kind.into(),
            line: problem.line,
            key: problem.key,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Autostart")]
pub struct AutostartDto {
    pub available: bool,
    pub mode: AutostartModeDto,
    pub other_executable: bool,
}

impl From<AutostartState> for AutostartDto {
    fn from(state: AutostartState) -> Self {
        Self {
            available: state.available,
            mode: state.mode.into(),
            other_executable: state.other_executable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Settings")]
pub struct SettingsDto {
    pub preferences: PreferencesDto,
    /// Lo que pide el escritorio; `null` si no se sabe.
    pub system_scheme: Option<ColorSchemeDto>,
    /// Lo ignorado de `config.toml`.
    pub warnings: Vec<ConfigProblemDto>,
    /// Con esto, no se consulta ni se enseña ningún repositorio.
    pub labels_problem: Option<ConfigProblemDto>,
    pub autostart: AutostartDto,
    /// Cerrar la ventana la deja en la bandeja.
    pub tray_available: bool,
    /// Dónde están los archivos, con `~` por la carpeta personal.
    pub config_dir: Option<String>,
    /// Lo escrito en `labels.toml`; `null` si no se puede usar.
    pub label_rules: Option<LabelRulesDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "Fonts")]
pub struct FontsDto {
    pub all: Vec<String>,
    pub monospace: Vec<String>,
}
