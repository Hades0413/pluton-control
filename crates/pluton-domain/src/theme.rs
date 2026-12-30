//! Temas propios: solo colores, con los mismos nombres que los del tema de serie, y legibles (WCAG AA). Un tema que
//! no cumple no se aplica. No admite CSS, direcciones ni tipografías: cada color es `#rrggbb` y nada más.

/// Los colores de un tema, con el nombre que tienen en `tokens.css` (sin `--color-`).
pub const TOKENS: [&str; 22] = [
    "surface",
    "surface-raised",
    "hover",
    "selected",
    "border",
    "border-strong",
    "text",
    "text-strong",
    "text-muted",
    "accent",
    "on-accent",
    "danger",
    "warning",
    "success",
    "info",
    "nav",
    "orbit",
    "danger-soft",
    "warning-soft",
    "success-soft",
    "info-soft",
    "accent-soft",
];
pub const MAX_THEME_FILE: usize = 16 * 1024;
pub const MAX_THEMES: usize = 50;
/// En caracteres.
pub const MAX_THEME_NAME: usize = 40;
const MAX_ID: usize = 40;
/// Lo que se repite de una clave desconocida.
const MAX_KEY_SHOWN: usize = 40;
const MAX_PROBLEMS: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Solo `#rrggbb`: ni nombres, ni `rgb()`, ni variables.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
        Some(Self(channel(0)?, channel(2)?, channel(4)?))
    }

    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    fn luminance(self) -> f64 {
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.0) + 0.7152 * linear(self.1) + 0.0722 * linear(self.2)
    }

    #[must_use]
    pub fn contrast(self, other: Self) -> f64 {
        let (one, two) = (self.luminance(), other.luminance());
        (one.max(two) + 0.05) / (one.min(two) + 0.05)
    }
}

/// Claro u oscuro: decide el aspecto de los controles del sistema y las barras de desplazamiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeBase {
    Dark,
    Light,
}

/// Un tema que ha pasado todas las comprobaciones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomTheme {
    pub name: String,
    pub base: ThemeBase,
    /// En el orden de [`TOKENS`].
    colors: [Rgb; TOKENS.len()],
}

impl CustomTheme {
    pub fn colors(&self) -> impl Iterator<Item = (&'static str, Rgb)> + '_ {
        TOKENS.into_iter().zip(self.colors.iter().copied())
    }

    #[must_use]
    pub fn color(&self, token: &str) -> Option<Rgb> {
        self.colors()
            .find_map(|(name, color)| (name == token).then_some(color))
    }

    /// El archivo que lo describe, tal como se exporta.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let base = match self.base {
            ThemeBase::Dark => "dark",
            ThemeBase::Light => "light",
        };
        let name = self.name.replace('\\', "\\\\").replace('"', "\\\"");
        let mut text = format!(
            "# Tema de Plutón Control. Solo colores \"#rrggbb\"; todos son obligatorios.\n\
             # Se comprueba el contraste (WCAG AA) y un tema que no cumple no se aplica.\n\
             name = \"{name}\"\nbase = \"{base}\" # \"dark\" o \"light\"\n\n[colors]\n"
        );
        for (token, color) in self.colors() {
            text.push_str(token);
            text.push_str(" = \"");
            text.push_str(&color.hex());
            text.push_str("\"\n");
        }
        text
    }
}

/// Lo leído de un archivo, antes de comprobarlo. Un valor que no sea texto llega como `None`.
#[derive(Debug, Clone, Default)]
pub struct ThemeDraft {
    pub name: Option<String>,
    pub base: Option<String>,
    pub colors: Vec<(String, Option<String>)>,
    /// Claves que no son parte de un tema.
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeProblem {
    /// El archivo no se puede leer como texto.
    Unreadable,
    TooLarge,
    /// El nombre del archivo no vale: ver [`is_theme_id`].
    FileName,
    /// No es TOML. La línea empieza en 1.
    Syntax {
        line: Option<u32>,
    },
    UnknownKey(String),
    MissingColor(&'static str),
    BadColor(&'static str),
    BadName,
    BadBase,
    /// Los contrastes van multiplicados por 100 (4,50 es 450).
    Contrast {
        foreground: &'static str,
        background: &'static str,
        ratio: u16,
        required: u16,
    },
}

/// Un nombre de archivo sin `.toml`: minúsculas, cifras, guion y guion bajo. Nada de rutas.
#[must_use]
pub fn is_theme_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
}

/// Un identificador a partir de un nombre o de un nombre de archivo; `tema` si no queda nada.
#[must_use]
pub fn theme_id(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        };
        if c.is_ascii_alphanumeric() || c == '_' {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
        if id.len() >= MAX_ID - 4 {
            break;
        }
    }
    let id = id.trim_end_matches('-');
    if id.is_empty() {
        "tema".to_owned()
    } else {
        id.to_owned()
    }
}

fn is_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= MAX_THEME_NAME
        && !name.chars().any(char::is_control)
}

/// Lo que tiene que leerse sobre qué, y cuánto (×100). Las mismas parejas que se comprueban en los temas de serie.
fn pairs() -> impl Iterator<Item = (&'static str, &'static str, u16)> {
    const SURFACES: [&str; 5] = ["surface", "surface-raised", "hover", "selected", "nav"];
    const TEXTS: [&str; 8] = [
        "text",
        "text-strong",
        "text-muted",
        "accent",
        "danger",
        "warning",
        "success",
        "info",
    ];
    const SOFT: [(&str, &str); 5] = [
        ("danger", "danger-soft"),
        ("warning", "warning-soft"),
        ("success", "success-soft"),
        ("info", "info-soft"),
        ("accent", "accent-soft"),
    ];
    let text = TEXTS
        .into_iter()
        .flat_map(|text| SURFACES.into_iter().map(move |on| (text, on, 450)));
    let soft = SOFT.into_iter().flat_map(|(state, on)| {
        ["text", "text-strong", "text-muted", "accent", state]
            .into_iter()
            .map(move |text| (text, on, 450))
    });
    // Bordes de control y foco (WCAG 1.4.11).
    let edges = ["border-strong", "accent"]
        .into_iter()
        .flat_map(|edge| SURFACES.into_iter().map(move |on| (edge, on, 300)));
    text.chain(soft)
        .chain([("on-accent", "accent", 450)])
        .chain(edges)
}

/// Comprueba el formato y después el contraste.
///
/// # Errors
///
/// Con todo lo que falla (hasta un tope), para corregirlo de una vez.
pub fn check(draft: &ThemeDraft) -> Result<CustomTheme, Vec<ThemeProblem>> {
    let mut problems: Vec<ThemeProblem> = draft
        .unknown
        .iter()
        .map(|key| ThemeProblem::UnknownKey(key.chars().take(MAX_KEY_SHOWN).collect()))
        .collect();
    let name = draft.name.as_deref().filter(|name| is_name(name));
    if name.is_none() {
        problems.push(ThemeProblem::BadName);
    }
    let base = match draft.base.as_deref() {
        Some("dark") => Some(ThemeBase::Dark),
        Some("light") => Some(ThemeBase::Light),
        _ => None,
    };
    if base.is_none() {
        problems.push(ThemeProblem::BadBase);
    }
    let mut colors = [None; TOKENS.len()];
    for (key, value) in &draft.colors {
        match TOKENS.iter().position(|token| token == key) {
            Some(at) => match value.as_deref().and_then(Rgb::parse) {
                Some(color) => colors[at] = Some(color),
                None => problems.push(ThemeProblem::BadColor(TOKENS[at])),
            },
            None => problems.push(ThemeProblem::UnknownKey(
                key.chars().take(MAX_KEY_SHOWN).collect(),
            )),
        }
    }
    for (token, color) in TOKENS.into_iter().zip(colors) {
        let written = draft.colors.iter().any(|(key, _)| key == token);
        if color.is_none() && !written {
            problems.push(ThemeProblem::MissingColor(token));
        }
    }
    let complete = colors.iter().all(Option::is_some);
    let theme = CustomTheme {
        name: name.unwrap_or_default().to_owned(),
        base: base.unwrap_or(ThemeBase::Dark),
        colors: colors.map(|color| color.unwrap_or(Rgb(0, 0, 0))),
    };
    if complete {
        for (foreground, background, required) in pairs() {
            let (Some(one), Some(two)) = (theme.color(foreground), theme.color(background)) else {
                continue;
            };
            let ratio = one.contrast(two);
            if ratio * 100.0 < f64::from(required) {
                // Truncado: 4,499 no se enseña como 4,50.
                problems.push(ThemeProblem::Contrast {
                    foreground,
                    background,
                    ratio: truncated(ratio),
                    required,
                });
            }
        }
    }
    if problems.is_empty() {
        Ok(theme)
    } else {
        problems.truncate(MAX_PROBLEMS);
        Err(problems)
    }
}

/// Entre 1 y 21, así que cabe de sobra.
fn truncated(ratio: f64) -> u16 {
    let hundredths = (ratio * 100.0).floor().clamp(0.0, 2100.0);
    format!("{hundredths:.0}").parse().unwrap_or(0)
}
