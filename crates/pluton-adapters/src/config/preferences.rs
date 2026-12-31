//! `config.toml`. Tolerante: lo que no se entiende se avisa y vale el valor por defecto.

use pluton_domain::account::is_owner_name;
use pluton_domain::ai::{AiProviderKind, AiSettings};
use pluton_domain::config::{ConfigFile, ConfigProblem, ProblemKind};
use pluton_domain::notice::{NoticeClass, QuietHours};
use pluton_domain::preferences::{
    Density, FONT_SIZES, HiddenOwners, Language, PreferenceChange, Preferences, Theme,
    is_app_identifier, is_font_name,
};
use pluton_domain::theme::is_theme_id;
use toml_edit::{Array, Document, DocumentMut, Item, Value};

use super::{ConfigWriteError, LoadedPreferences, interface, line_of};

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
# custom_theme = ""         # un tema tuyo: el nombre de su archivo en themes/, sin ".toml"
# my_pc = false             # «Mi PC»: leer discos, memoria y actualizaciones de este equipo
#
# check_updates = true      # mirar como mucho una vez al día si hay una versión nueva (sin token)
#
# Avisos del escritorio: solo de lo que aparece nuevo.
# notifications = true
# muted_notices = []        # "secrets", "critical", "ci", "deployments", "tokens"
# notice_repo_names = false # el aviso puede verse con la pantalla bloqueada
# quiet_hours = ""          # p. ej. "22:00-08:00", en hora local; "" es sin silencio
#
# Asistente de IA, apagado por defecto. La clave no va aquí: se guarda en el llavero.
# assistant = false
# ai_provider = "anthropic" # "anthropic" o "openai" (cualquier servicio compatible, con su dirección)
# ai_base_url = ""          # solo con "openai": https, o http hacia este equipo
# ai_model = ""             # sin modelo por defecto: se elige de la lista del proveedor
# ai_max_output_tokens = 4096
# ai_daily_tokens = 200000  # al llegar, no se envía nada más
# ai_monthly_tokens = 2000000
# ai_input_price = ""       # tu precio en dólares por millón de tokens, para estimar el coste
# ai_output_price = ""
#
# Nota semanal en Markdown (p. ej. en tu bóveda de Obsidian).
# note_weekly = false       # escribirla sola una vez por semana con la aplicación abierta
# note_folder = ""          # carpeta, con su ruta completa
# note_hide_private = true  # no nombrar repositorios privados ni de clientes
#
# «Conectar con GitHub»: los identificadores públicos de tu GitHub App (ver docs/github-app.md).
# github_app_client_id = ""
# github_app_slug = ""
#
# Lo que recuerda la interfaz; la aplicación lo escribe sola.
# selected_owner = ""       # propietario elegido en la cabecera; "" es todos
# page_size = 25            # 25, 50 o 100
# show_help = true          # «Mostrar explicaciones»
# review_dependencies = false # al subir, preguntar a GitHub por vulnerabilidades de las dependencias
# act_on_labeled = false     # actuar en GitHub también en los repositorios de trabajo y de cliente
# start_screen = "today"    # "today", "repos", "git", "ci", "pulls", "calendar", "trends", "assistant", "pc", "guide" o "settings"
# module_order = []         # orden del menú; lo que falte va al final
# hidden_modules = []       # "repos", "git", "ci", "pulls", "calendar", "trends", "assistant", "pc", "guide"; «Hoy» y «Ajustes» no se ocultan
# saved_views = []          # { name = "…", screen = "repos" o "today", filters = { … } }
"#;

const KEYS: [&str; 28] = [
    "theme",
    "language",
    "density",
    "font_size",
    "font_ui",
    "font_mono",
    "hidden_owners",
    "custom_theme",
    "my_pc",
    "check_updates",
    "notifications",
    "muted_notices",
    "notice_repo_names",
    "quiet_hours",
    "assistant",
    "ai_provider",
    "ai_base_url",
    "ai_model",
    "ai_max_output_tokens",
    "ai_daily_tokens",
    "ai_monthly_tokens",
    "ai_input_price",
    "ai_output_price",
    "note_weekly",
    "note_folder",
    "note_hide_private",
    "github_app_client_id",
    "github_app_slug",
];

const PROVIDERS: [(&str, AiProviderKind); 2] = [
    ("anthropic", AiProviderKind::Anthropic),
    ("openai", AiProviderKind::OpenAiCompatible),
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

fn theme_file(item: &Item, target: &mut Option<String>) -> Option<()> {
    let id = item.as_str()?;
    if !id.is_empty() && !is_theme_id(id) {
        return None;
    }
    *target = (!id.is_empty()).then(|| id.to_owned());
    Some(())
}

/// Un valor que solo se acepta si la configuración sigue siendo válida con él.
fn ai(target: &mut AiSettings, change: impl FnOnce(&mut AiSettings)) -> Option<()> {
    let mut next = target.clone();
    change(&mut next);
    next.is_valid().then(|| *target = next)
}

/// Dólares por millón de tokens; `""` es sin precio. Se guarda en microdólares.
fn price(item: &Item, target: &mut Option<u64>) -> Option<()> {
    if item.as_str() == Some("") {
        *target = None;
        return Some(());
    }
    let dollars = item.as_float().or_else(|| {
        let whole = item
            .as_integer()
            .and_then(|value| i32::try_from(value).ok())?;
        Some(f64::from(whole))
    })?;
    if !(0.0..=1_000.0).contains(&dollars) {
        return None;
    }
    *target = Some(format!("{:.0}", dollars * 1e6).parse().ok()?);
    Some(())
}

fn written_price(price: Option<u64>) -> Value {
    price
        .and_then(|micro| {
            format!("{}.{:06}", micro / 1_000_000, micro % 1_000_000)
                .parse::<f64>()
                .ok()
        })
        .map_or_else(|| "".into(), Into::into)
}

fn number<T: TryFrom<i64>>(item: &Item) -> Option<T> {
    item.as_integer().and_then(|value| T::try_from(value).ok())
}

fn app_identifier(item: &Item, target: &mut Option<String>) -> Option<()> {
    let text = item.as_str()?;
    if !text.is_empty() && !is_app_identifier(text) {
        return None;
    }
    *target = (!text.is_empty()).then(|| text.to_owned());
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

/// Las claves del asistente, la nota y la GitHub App. Una desconocida no es un valor mal escrito.
fn feature(key: &str, item: &Item, preferences: &mut Preferences) -> Option<()> {
    match key {
        // Solo un `true` explícito lo enciende.
        "assistant" => item
            .as_bool()
            .map(|enabled| preferences.ai.enabled = enabled),
        "ai_provider" => named(&PROVIDERS, item).map(|provider| preferences.ai.provider = provider),
        "ai_base_url" => item.as_str().and_then(|base| {
            ai(&mut preferences.ai, |next| {
                base.clone_into(&mut next.base_url);
            })
        }),
        "ai_model" => item.as_str().and_then(|model| {
            ai(&mut preferences.ai, |next| {
                model.clone_into(&mut next.model);
            })
        }),
        "ai_max_output_tokens" => number(item).and_then(|tokens| {
            ai(&mut preferences.ai, |next| {
                next.max_output_tokens = tokens;
            })
        }),
        "ai_daily_tokens" => number(item).and_then(|tokens| {
            ai(&mut preferences.ai, |next| {
                next.daily_token_limit = tokens;
            })
        }),
        "ai_monthly_tokens" => number(item).and_then(|tokens| {
            ai(&mut preferences.ai, |next| {
                next.monthly_token_limit = tokens;
            })
        }),
        "ai_input_price" => price(item, &mut preferences.ai.input_price),
        "ai_output_price" => price(item, &mut preferences.ai.output_price),
        "note_weekly" => item
            .as_bool()
            .map(|weekly| preferences.note.automatic = weekly),
        "note_folder" => item.as_str().and_then(|folder| {
            let mut next = preferences.note.clone();
            folder.clone_into(&mut next.folder);
            next.is_valid().then(|| preferences.note = next)
        }),
        "note_hide_private" => item
            .as_bool()
            .map(|hide| preferences.note.hide_private_names = hide),
        "github_app_client_id" => app_identifier(item, &mut preferences.github_app.client_id),
        "github_app_slug" => app_identifier(item, &mut preferences.github_app.slug),
        _ => Some(()),
    }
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
            "custom_theme" => theme_file(item, &mut preferences.custom_theme),
            // Solo un `true` explícito lo enciende.
            "my_pc" => item.as_bool().map(|enabled| preferences.my_pc = enabled),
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
            key if interface::KEYS.contains(&key) => {
                interface::read(key, item, &mut preferences.interface)
            }
            _ => feature(key, item, preferences),
        };
        let kind = if !KEYS.contains(&key) && !interface::KEYS.contains(&key) {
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
        PreferenceChange::SelectedOwner(owner) => ("selected_owner", owner.as_str().into()),
        PreferenceChange::PageSize(size) => ("page_size", i64::from(*size).into()),
        PreferenceChange::ShowHelp(show) => ("show_help", (*show).into()),
        PreferenceChange::ReviewDependencies(on) => ("review_dependencies", (*on).into()),
        PreferenceChange::ActOnLabeled(on) => ("act_on_labeled", (*on).into()),
        PreferenceChange::StartScreen(screen) => ("start_screen", interface::module_name(*screen)),
        PreferenceChange::ModuleOrder(order) => ("module_order", interface::written_modules(order)),
        PreferenceChange::HiddenModules(hidden) => {
            ("hidden_modules", interface::written_modules(hidden))
        }
        PreferenceChange::SavedViews(views) => ("saved_views", interface::written_views(views)),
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
        PreferenceChange::CustomTheme(id) => ("custom_theme", id.as_deref().unwrap_or("").into()),
        PreferenceChange::MyPc(enabled) => ("my_pc", (*enabled).into()),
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
        PreferenceChange::AiEnabled(enabled) => ("assistant", (*enabled).into()),
        PreferenceChange::AiProvider(provider) => {
            ("ai_provider", name_of(&PROVIDERS, provider).into())
        }
        PreferenceChange::AiBaseUrl(base) => ("ai_base_url", base.as_str().into()),
        PreferenceChange::AiModel(model) => ("ai_model", model.as_str().into()),
        PreferenceChange::AiMaxOutputTokens(tokens) => {
            ("ai_max_output_tokens", i64::from(*tokens).into())
        }
        PreferenceChange::AiDailyTokens(tokens) => (
            "ai_daily_tokens",
            i64::try_from(*tokens).unwrap_or(i64::MAX).into(),
        ),
        PreferenceChange::AiMonthlyTokens(tokens) => (
            "ai_monthly_tokens",
            i64::try_from(*tokens).unwrap_or(i64::MAX).into(),
        ),
        PreferenceChange::AiInputPrice(price) => ("ai_input_price", written_price(*price)),
        PreferenceChange::AiOutputPrice(price) => ("ai_output_price", written_price(*price)),
        PreferenceChange::NoteAutomatic(weekly) => ("note_weekly", (*weekly).into()),
        PreferenceChange::NoteFolder(folder) => ("note_folder", folder.as_str().into()),
        PreferenceChange::NoteHidePrivate(hide) => ("note_hide_private", (*hide).into()),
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
        // «Mi PC» no es apariencia: se queda como esté.
        PreferenceChange::CustomTheme(defaults.custom_theme),
        // El propietario elegido y las vistas guardadas no son apariencia y se quedan.
        PreferenceChange::PageSize(defaults.interface.page_size),
        PreferenceChange::ShowHelp(defaults.interface.show_help),
        PreferenceChange::StartScreen(defaults.interface.start_screen),
        PreferenceChange::ModuleOrder(defaults.interface.module_order),
        PreferenceChange::HiddenModules(defaults.interface.hidden_modules),
    ]
    .into_iter()
    .filter(|change| written.contains_key(entry(change).0))
    .collect();
    apply(text, &changes)
}
