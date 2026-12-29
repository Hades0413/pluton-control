//! `config.toml`. Tolerante: lo que no se entiende se avisa y vale el valor por defecto.

use pluton_domain::account::is_owner_name;
use pluton_domain::config::{ConfigFile, ConfigProblem, ProblemKind};
use pluton_domain::notice::{NoticeClass, QuietHours};
use pluton_domain::preferences::{
    Density, FONT_SIZES, HiddenOwners, Language, PreferenceChange, Preferences, Theme, is_font_name,
};
use toml_edit::{Array, Document, DocumentMut, Item, Value};

use super::{ConfigWriteError, LoadedPreferences, line_of};

pub const TEMPLATE: &str = r#"# Preferencias de Plutón Control. Lo comentado usa el valor por defecto; la aplicación también escribe aquí.
# Las etiquetas y las exclusiones van aparte, en labels.toml.
#
# theme = "hades"           # "hades", "light", "dark" o "system" (seguir al sistema)
# language = "es"           # "es" o "en"
# density = "comfortable"   # "comfortable" o "compact"
# font_size = 14            # de 12 a 20
# font_ui = ""              # familia instalada; "" es la del sistema
# font_mono = ""
#
# Propietarios que no quieres ver: no salen en las vistas, los recuentos ni el icono, y dejan de sincronizarse. Se
# conservan su cuenta, su token y lo ya descargado; al quitarlos de la lista vuelven. No es lo mismo que excluirlos en
# labels.toml: lo excluido no se consulta ni se guarda.
# hidden_owners = ["example-org"]
#
# check_updates = true      # mirar como mucho una vez al día si hay una versión nueva (sin token)
#
# Avisos del escritorio: solo de lo que aparece nuevo.
# notifications = true
# muted_notices = []        # "secrets", "critical", "ci", "deployments", "tokens"
# notice_repo_names = false # el aviso puede verse con la pantalla bloqueada
# quiet_hours = ""          # p. ej. "22:00-08:00", en hora local; "" es sin silencio
"#;

const KEYS: [&str; 12] = [
    "theme",
    "language",
    "density",
    "font_size",
    "font_ui",
    "font_mono",
    "hidden_owners",
    "check_updates",
    "notifications",
    "muted_notices",
    "notice_repo_names",
    "quiet_hours",
];

const THEMES: [(&str, Theme); 4] = [
    ("hades", Theme::Hades),
    ("light", Theme::Light),
    ("dark", Theme::Dark),
    ("system", Theme::System),
];
const LANGUAGES: [(&str, Language); 2] = [("es", Language::Spanish), ("en", Language::English)];
const DENSITIES: [(&str, Density); 2] = [
    ("comfortable", Density::Comfortable),
    ("compact", Density::Compact),
];

const NOTICES: [(&str, NoticeClass); 5] = [
    ("secrets", NoticeClass::LeakedSecret),
    ("critical", NoticeClass::CriticalAlert),
    ("ci", NoticeClass::BrokenCi),
    ("deployments", NoticeClass::FailedDeployment),
    ("tokens", NoticeClass::Token),
];

/// Las clases que se entienden se quedan calladas aunque haya otras que no.
fn muted(item: &Item, target: &mut Vec<NoticeClass>) -> Option<()> {
    let listed = item.as_array()?;
    *target = listed
        .iter()
        .filter_map(|value| {
            let text = value.as_str()?;
            let found = NOTICES.iter().find(|(name, _)| *name == text);
            found.map(|&(_, class)| class)
        })
        .collect();
    let understood = target.len() == listed.len();
    target.sort_unstable();
    target.dedup();
    understood.then_some(())
}

/// `"HH:MM"` en minutos desde la medianoche.
fn minute(text: &str) -> Option<u16> {
    let (hours, minutes) = text.split_once(':')?;
    let part = |text: &str, limit: u16| {
        (text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse::<u16>().ok())
            .flatten()
            .filter(|&value| value < limit)
    };
    Some(part(hours, 24)? * 60 + part(minutes, 60)?)
}

fn quiet(item: &Item, target: &mut Option<QuietHours>) -> Option<()> {
    let text = item.as_str()?;
    if text.is_empty() {
        *target = None;
        return Some(());
    }
    let (from, to) = text.split_once('-')?;
    let hours = QuietHours {
        from: minute(from)?,
        to: minute(to)?,
    };
    *target = Some(hours).filter(|hours| hours.is_valid());
    target.map(|_| ())
}

fn written_quiet(quiet: Option<QuietHours>) -> String {
    let clock = |minute: u16| format!("{:02}:{:02}", minute / 60, minute % 60);
    quiet.map_or_else(String::new, |hours| {
        format!("{}-{}", clock(hours.from), clock(hours.to))
    })
}

fn named<T: Copy>(table: &[(&str, T)], item: &Item) -> Option<T> {
    let text = item.as_str()?;
    table
        .iter()
        .find(|(name, _)| *name == text)
        .map(|&(_, value)| value)
}

fn name_of<T: PartialEq>(table: &[(&'static str, T)], value: &T) -> &'static str {
    table
        .iter()
        .find(|(_, each)| each == value)
        .map_or("", |&(name, _)| name)
}

/// Escribe en `target` la fuente pedida; `""` es la del sistema. `None` si el valor no vale.
fn font(item: &Item, target: &mut Option<String>) -> Option<()> {
    let name = item.as_str()?;
    if !name.is_empty() && !is_font_name(name) {
        return None;
    }
    *target = (!name.is_empty()).then(|| name.to_owned());
    Some(())
}

/// Se queda con los nombres válidos aunque haya otros que no: uno mal escrito no debe volver a mostrar al resto.
fn hidden(item: &Item, target: &mut HiddenOwners) -> Option<()> {
    let listed = item.as_array()?;
    target.0 = listed
        .iter()
        .filter_map(toml_edit::Value::as_str)
        .filter(|owner| is_owner_name(owner))
        .map(str::to_owned)
        .collect();
    (target.0.len() == listed.len() && target.is_valid()).then_some(())
}

pub fn parse(text: &str) -> LoadedPreferences {
    let problem = |kind, offset: Option<usize>, key: Option<&str>| ConfigProblem {
        file: ConfigFile::Preferences,
        kind,
        line: offset.map(|offset| line_of(text, offset)),
        key: key.map(str::to_owned),
    };
    let mut loaded = LoadedPreferences::default();
    let document = match Document::parse(text) {
        Ok(document) => document,
        Err(error) => {
            let offset = error.span().map(|span| span.start);
            loaded
                .problems
                .push(problem(ProblemKind::Syntax, offset, None));
            return loaded;
        }
    };
    let preferences = &mut loaded.preferences;
    let root = document.as_table();
    for (key, item) in root {
        let understood = match key {
            "theme" => named(&THEMES, item).map(|theme| preferences.theme = theme),
            "language" => named(&LANGUAGES, item).map(|language| preferences.language = language),
            "density" => named(&DENSITIES, item).map(|density| preferences.density = density),
            "font_size" => item
                .as_integer()
                .and_then(|size| u8::try_from(size).ok())
                .filter(|size| FONT_SIZES.contains(size))
                .map(|size| preferences.font_size = size),
            "font_ui" => font(item, &mut preferences.font_ui),
            "font_mono" => font(item, &mut preferences.font_mono),
            "hidden_owners" => hidden(item, &mut preferences.hidden_owners),
            "check_updates" => item
                .as_bool()
                .map(|check| preferences.check_updates = check),
            "notifications" => item
                .as_bool()
                .map(|enabled| preferences.notices.enabled = enabled),
            "muted_notices" => muted(item, &mut preferences.notices.muted),
            "notice_repo_names" => item
                .as_bool()
                .map(|names| preferences.notices.repo_names = names),
            "quiet_hours" => quiet(item, &mut preferences.notices.quiet),
            _ => Some(()),
        };
        let kind = if !KEYS.contains(&key) {
            ProblemKind::UnknownKey
        } else if understood.is_none() {
            ProblemKind::InvalidValue
        } else {
            continue;
        };
        let offset = root
            .key(key)
            .and_then(toml_edit::Key::span)
            .or_else(|| item.span())
            .map(|span| span.start);
        loaded.problems.push(problem(kind, offset, Some(key)));
    }
    loaded
}

fn entry(change: &PreferenceChange) -> (&'static str, Value) {
    match change {
        PreferenceChange::Theme(theme) => ("theme", name_of(&THEMES, theme).into()),
        PreferenceChange::Language(language) => ("language", name_of(&LANGUAGES, language).into()),
        PreferenceChange::Density(density) => ("density", name_of(&DENSITIES, density).into()),
        PreferenceChange::FontSize(size) => ("font_size", i64::from(*size).into()),
        PreferenceChange::FontUi(name) => ("font_ui", name.as_deref().unwrap_or("").into()),
        PreferenceChange::FontMono(name) => ("font_mono", name.as_deref().unwrap_or("").into()),
        PreferenceChange::HiddenOwners(owners) => (
            "hidden_owners",
            owners
                .0
                .iter()
                .map(String::as_str)
                .collect::<Array>()
                .into(),
        ),
        PreferenceChange::CheckUpdates(check) => ("check_updates", (*check).into()),
        PreferenceChange::Notices(enabled) => ("notifications", (*enabled).into()),
        PreferenceChange::MutedNotices(classes) => (
            "muted_notices",
            classes
                .iter()
                .map(|class| name_of(&NOTICES, class))
                .collect::<Array>()
                .into(),
        ),
        PreferenceChange::NoticeRepoNames(names) => ("notice_repo_names", (*names).into()),
        PreferenceChange::QuietHours(hours) => ("quiet_hours", written_quiet(*hours).into()),
    }
}

fn document(text: &str) -> Result<DocumentMut, ConfigWriteError> {
    text.parse().map_err(|_| ConfigWriteError::Unsafe)
}

/// Sustituye un valor sin perder el comentario de su línea.
fn set(document: &mut DocumentMut, key: &str, mut value: Value) -> Result<(), ConfigWriteError> {
    match document.get_mut(key) {
        Some(Item::Value(current)) => {
            *value.decor_mut() = current.decor().clone();
            *current = value;
        }
        // Una sección con ese nombre no la escribió la aplicación: no se borra.
        Some(_) => return Err(ConfigWriteError::Unsafe),
        None => {
            document.insert(key, Item::Value(value));
        }
    }
    Ok(())
}

pub fn apply(text: &str, changes: &[PreferenceChange]) -> Result<String, ConfigWriteError> {
    let mut document = document(text)?;
    for change in changes {
        let (key, value) = entry(change);
        set(&mut document, key, value)?;
    }
    Ok(document.to_string())
}

/// Devuelve la apariencia a sus valores por defecto; los propietarios ocultos, los avisos y la comprobación de
/// versiones no lo son y se quedan. Solo lo que está escrito: lo comentado ya es el valor por defecto. No se quita ninguna clave, porque con ella se
/// iría el comentario que tuviera encima.
pub fn reset(text: &str) -> Result<String, ConfigWriteError> {
    let written = document(text)?;
    let defaults = Preferences::default();
    let changes: Vec<PreferenceChange> = [
        PreferenceChange::Theme(defaults.theme),
        PreferenceChange::Language(defaults.language),
        PreferenceChange::Density(defaults.density),
        PreferenceChange::FontSize(defaults.font_size),
        PreferenceChange::FontUi(defaults.font_ui),
        PreferenceChange::FontMono(defaults.font_mono),
    ]
    .into_iter()
    .filter(|change| written.contains_key(entry(change).0))
    .collect();
    apply(text, &changes)
}
