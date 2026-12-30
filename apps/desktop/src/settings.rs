//! Ajustes de la aplicación en marcha: preferencias, problemas de los archivos, arranque con el sistema y lo que se
//! sabe del escritorio. No depende del núcleo: funciona aunque la caché no abra.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use pluton_adapters::{
    Autostart, ConfigWriteError, FontFamilies, LabelsEdit, LocalConfig, LocalSystem, LocalThemes,
};
use pluton_contract::{ErrorCodeDto, FontsDto, PreferenceChangeDto, SettingsDto};
use pluton_domain::preferences::{ColorScheme, Preferences, Theme};
use pluton_domain::theme::{CustomTheme, ThemeBase};

/// Los dos archivos de configuración y los de temas.
type Stamp = (
    [Option<(SystemTime, u64)>; 2],
    Vec<(String, Option<SystemTime>, u64)>,
);
pub type FontLister = fn() -> FontFamilies;

pub struct Desktop {
    pub config: LocalConfig,
    pub themes: LocalThemes,
    /// «Mi PC»; sin [`Desktop::with_system`] no hay equipo que leer.
    pub system: LocalSystem,
    autostart: Autostart,
    home: Option<PathBuf>,
    fonts: FontLister,
    scheme: Mutex<Option<ColorScheme>>,
    tray: AtomicBool,
    seen: Mutex<Stamp>,
}

impl Desktop {
    pub fn new(
        config: LocalConfig,
        autostart: Autostart,
        home: Option<PathBuf>,
        fonts: FontLister,
    ) -> Self {
        let themes = LocalThemes::new(config.dir());
        let seen = Mutex::new((config.stamp(), themes.stamp()));
        Self {
            config,
            themes,
            system: LocalSystem::new(PathBuf::from("/nonexistent"), |_| None),
            autostart,
            home,
            fonts,
            scheme: Mutex::default(),
            tray: AtomicBool::new(false),
            seen,
        }
    }

    /// El equipo de verdad; las pruebas no lo tocan.
    pub fn with_system(mut self, system: LocalSystem) -> Self {
        self.system = system;
        self
    }

    /// El tema propio elegido, si sigue ahí y sigue valiendo.
    pub fn custom_theme(&self, preferences: &Preferences) -> Option<CustomTheme> {
        self.themes.load(preferences.custom_theme.as_deref()?)
    }

    pub fn preferences(&self) -> Preferences {
        self.config.load_preferences().preferences
    }

    pub fn scheme(&self) -> Option<ColorScheme> {
        *self.scheme.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Devuelve si ha cambiado.
    pub fn set_scheme(&self, scheme: Option<ColorScheme>) -> bool {
        let mut current = self.scheme.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *current, scheme) != scheme
    }

    pub fn tray_ready(&self) -> bool {
        self.tray.load(Ordering::Relaxed)
    }

    /// Devuelve si ha cambiado.
    pub fn set_tray_ready(&self, ready: bool) -> bool {
        self.tray.swap(ready, Ordering::Relaxed) != ready
    }

    /// Si alguien ha tocado los archivos desde la última vez que se preguntó.
    pub fn files_changed(&self) -> bool {
        let now = (self.config.stamp(), self.themes.stamp());
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = *seen != now;
        *seen = now;
        changed
    }

    /// Una carpeta propia, sin la ruta de la carpeta personal.
    pub fn shown(&self, dir: Option<&Path>) -> Option<String> {
        let dir = dir?;
        let under_home = self
            .home
            .as_deref()
            .and_then(|home| dir.strip_prefix(home).ok());
        Some(match under_home {
            Some(rest) => format!("~/{}", rest.display()),
            None => dir.display().to_string(),
        })
    }

    /// Excluye, vuelve a incluir o etiqueta en `labels.toml`.
    pub fn edit_labels(&self, change: &LabelsEdit) -> Result<(), ErrorCodeDto> {
        self.config.edit_labels(change).map(drop).map_err(|error| {
            tracing::warn!(%error, "labels.toml was not changed");
            match error {
                ConfigWriteError::Broken => ErrorCodeDto::Config,
                ConfigWriteError::CoveredByOwner => ErrorCodeDto::CoveredByOwner,
                _ => ErrorCodeDto::ConfigNotSaved,
            }
        })
    }

    pub fn settings(&self) -> SettingsDto {
        let loaded = self.config.load_preferences();
        let rules = self.config.load_labels();
        SettingsDto {
            preferences: loaded.preferences.into(),
            system_scheme: self.scheme().map(Into::into),
            warnings: loaded.problems.into_iter().map(Into::into).collect(),
            label_rules: rules.as_ref().ok().map(Into::into),
            labels_problem: rules.err().map(Into::into),
            autostart: self.autostart.state().into(),
            tray_available: self.tray_ready(),
            config_dir: self.shown(self.config.dir()),
        }
    }

    pub fn set_preference(&self, change: PreferenceChangeDto) -> Result<(), ErrorCodeDto> {
        self.config
            .save_preference(&change.into())
            .map_err(|error| not_saved(&error))
    }

    pub fn reset_preferences(&self) -> Result<(), ErrorCodeDto> {
        self.config
            .reset_preferences()
            .map_err(|error| not_saved(&error))
    }

    pub fn set_autostart(&self, enabled: bool, hidden: bool) -> Result<(), ErrorCodeDto> {
        let changed = if enabled {
            self.autostart.enable(hidden)
        } else {
            self.autostart.disable()
        };
        changed.map_err(|error| {
            tracing::warn!(kind = %error.kind(), "the autostart entry could not be changed");
            ErrorCodeDto::AutostartFailed
        })
    }

    pub fn fonts(&self) -> FontLister {
        self.fonts
    }
}

fn not_saved(error: &ConfigWriteError) -> ErrorCodeDto {
    tracing::warn!(%error, "the preferences were not saved");
    ErrorCodeDto::ConfigNotSaved
}

pub fn fonts_dto(found: FontFamilies) -> FontsDto {
    FontsDto {
        all: found.all,
        monospace: found.monospace,
    }
}

/// Los colores de fondo de `tokens.css`, para que la ventana no nazca blanca.
pub fn background(
    theme: Theme,
    scheme: Option<ColorScheme>,
    custom: Option<&CustomTheme>,
) -> (u8, u8, u8) {
    if let Some(color) = custom.and_then(|custom| custom.color("surface")) {
        return (color.0, color.1, color.2);
    }
    match theme_name(theme, scheme) {
        "light" => (0xf4, 0xf5, 0xf8),
        "dark" => (0x16, 0x17, 0x1a),
        _ => (0x12, 0x15, 0x1e),
    }
}

/// El tema que se ve, igual que `resolveTheme` en la interfaz.
fn theme_name(theme: Theme, scheme: Option<ColorScheme>) -> &'static str {
    match (theme, scheme) {
        (Theme::Light, _) | (Theme::System, Some(ColorScheme::Light)) => "light",
        (Theme::Dark, _) | (Theme::System, Some(ColorScheme::Dark)) => "dark",
        (Theme::Hades, _) | (Theme::System, None) => "hades",
    }
}

/// Lo que se aplica antes de pintar nada, para que no parpadee otro tema. Solo lleva valores de listas cerradas y un
/// número: nada de texto de la persona. De un tema propio, los colores ya interpretados y vueltos a escribir.
pub fn boot_script(
    preferences: &Preferences,
    scheme: Option<ColorScheme>,
    custom: Option<&CustomTheme>,
) -> String {
    let theme = match custom.map(|custom| custom.base) {
        Some(ThemeBase::Dark) => "dark",
        Some(ThemeBase::Light) => "light",
        None => theme_name(preferences.theme, scheme),
    };
    let mut colors = String::new();
    for (token, color) in custom.into_iter().flat_map(CustomTheme::colors) {
        colors.push_str("root.style.setProperty('--color-");
        colors.push_str(token);
        colors.push_str("','");
        colors.push_str(&color.hex());
        colors.push_str("');");
    }
    let language = match preferences.language {
        pluton_domain::preferences::Language::Spanish => "es",
        pluton_domain::preferences::Language::English => "en",
    };
    let density = match preferences.density {
        pluton_domain::preferences::Density::Comfortable => "comfortable",
        pluton_domain::preferences::Density::Compact => "compact",
    };
    let scale = f64::from(preferences.font_size) * 100.0
        / f64::from(pluton_domain::preferences::DEFAULT_FONT_SIZE);
    format!(
        "(()=>{{const apply=()=>{{const root=document.documentElement;if(!root)return false;\
         root.dataset.theme='{theme}';root.dataset.density='{density}';root.lang='{language}';\
         root.style.fontSize='{scale:.4}%';{colors}return true}};\
         if(!apply())new MutationObserver((_,o)=>{{if(apply())o.disconnect()}}).observe(document,{{childList:true}})}})()"
    )
}

#[cfg(test)]
mod tests {
    use pluton_domain::preferences::{ColorScheme, Preferences, Theme};

    use super::{background, boot_script, theme_name};

    #[test]
    fn the_first_paint_already_has_the_chosen_theme() {
        let preferences = Preferences {
            theme: Theme::System,
            font_size: 16,
            font_ui: Some("x';alert(1)//".to_owned()),
            ..Preferences::default()
        };

        let script = boot_script(&preferences, Some(ColorScheme::Light), None);

        assert!(script.contains("dataset.theme='light'"), "{script}");
        assert!(script.contains("fontSize='114.2857%'"), "{script}");
        assert!(!script.contains("alert"));
        assert_eq!(theme_name(Theme::System, None), "hades");
        assert_eq!(theme_name(Theme::Hades, Some(ColorScheme::Light)), "hades");
    }

    #[test]
    fn the_window_background_matches_the_design_tokens() {
        let css = include_str!("../../../ui/src/styles/tokens.css");
        for (theme, name) in [
            (Theme::Hades, "hades"),
            (Theme::Light, "light"),
            (Theme::Dark, "dark"),
        ] {
            let block = css
                .split(&format!(":root[data-theme='{name}'] {{"))
                .nth(1)
                .unwrap();
            let (r, g, b) = background(theme, None, None);
            let colour = format!("--color-surface: #{r:02x}{g:02x}{b:02x};");
            assert!(block.split('}').next().unwrap().contains(&colour), "{name}");
        }
    }
}
