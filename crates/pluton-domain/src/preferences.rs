//! Preferencias de la persona y estado del arranque con el sistema.

use std::ops::RangeInclusive;

/// Tamaños de letra admitidos, en píxeles.
pub const FONT_SIZES: RangeInclusive<u8> = 12..=20;
pub const DEFAULT_FONT_SIZE: u8 = 14;
const MAX_FONT_NAME: usize = 100;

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

/// Lo que se guarda en `config.toml`. Una fuente a `None` es la del sistema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub theme: Theme,
    pub language: Language,
    pub density: Density,
    pub font_size: u8,
    pub font_ui: Option<String>,
    pub font_mono: Option<String>,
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
}

impl PreferenceChange {
    /// Falso si el valor no se puede guardar.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::FontSize(size) => FONT_SIZES.contains(size),
            Self::FontUi(name) | Self::FontMono(name) => name.as_deref().is_none_or(is_font_name),
            Self::Theme(_) | Self::Language(_) | Self::Density(_) => true,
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
