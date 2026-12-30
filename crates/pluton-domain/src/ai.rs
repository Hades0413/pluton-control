//! Reglas del asistente de solo lectura: a dónde se puede enviar, qué repositorios se pueden compartir y cuánto se
//! puede gastar. Todo apagado y sin modelo por defecto.

use std::collections::BTreeMap;

use crate::labels::LabelRules;
use crate::preferences::HiddenOwners;
use crate::repo::{Repo, Visibility};
use crate::time::{Timestamp, day_number, year_month};

/// La única dirección de Anthropic: su clave no se envía a ningún otro sitio.
pub const ANTHROPIC_BASE: &str = "https://api.anthropic.com";

pub const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 4_096;
pub const MIN_OUTPUT_TOKENS: u32 = 256;
pub const MAX_OUTPUT_TOKENS: u32 = 32_000;
pub const DEFAULT_DAILY_TOKENS: u64 = 200_000;
pub const DEFAULT_MONTHLY_TOKENS: u64 = 2_000_000;
/// Tope de los topes: mil millones.
pub const MAX_TOKEN_LIMIT: u64 = 1_000_000_000;
/// Mil dólares por millón de tokens, en microdólares.
pub const MAX_PRICE: u64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiProviderKind {
    #[default]
    Anthropic,
    /// Cualquier servicio con la interfaz de `OpenAI`, por su dirección base.
    OpenAiCompatible,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSettings {
    pub enabled: bool,
    pub provider: AiProviderKind,
    /// Solo para [`AiProviderKind::OpenAiCompatible`].
    pub base_url: String,
    /// Vacío: sin elegir. No hay ningún modelo escrito a fuego.
    pub model: String,
    pub max_output_tokens: u32,
    pub daily_token_limit: u64,
    pub monthly_token_limit: u64,
    /// Microdólares por millón de tokens de entrada, puestos por la persona.
    pub input_price: Option<u64>,
    pub output_price: Option<u64>,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: AiProviderKind::Anthropic,
            base_url: String::new(),
            model: String::new(),
            max_output_tokens: DEFAULT_MAX_OUTPUT_TOKENS,
            daily_token_limit: DEFAULT_DAILY_TOKENS,
            monthly_token_limit: DEFAULT_MONTHLY_TOKENS,
            input_price: None,
            output_price: None,
        }
    }
}

/// A dónde se envía. Solo se construye desde una dirección admitida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub provider: AiProviderKind,
    /// Sin barra final.
    pub base: String,
    /// Esquema, servidor y puerto: la clave guardada solo vale para este.
    pub origin: String,
    pub host: String,
    pub loopback: bool,
}

fn is_loopback(host: &str) -> bool {
    host == "localhost"
        || host == "[::1]"
        || host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// HTTPS, o HTTP solo hacia este equipo; sin usuario, parámetros, fragmento ni caracteres raros.
#[must_use]
pub fn endpoint(provider: AiProviderKind, base: &str) -> Option<Endpoint> {
    let base = base.trim_end_matches('/');
    let plain = base.len() <= 300
        && base.bytes().all(|byte| byte.is_ascii_graphic())
        && !base.contains(['@', '\\', '?', '#', '%']);
    let (scheme, rest) = base.split_once("://").filter(|_| plain)?;
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']')?;
        let (host, after) = authority.split_at(end + 1);
        (
            host,
            after
                .strip_prefix(':')
                .or((after.is_empty()).then_some(""))?,
        )
    } else {
        authority.split_once(':').unwrap_or((authority, ""))
    };
    // `api.github.com.` es el mismo servidor que `api.github.com`.
    let host = host.to_ascii_lowercase();
    let host = host.trim_end_matches('.').to_owned();
    let named = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-[]:".contains(&byte));
    let port_ok = port.is_empty()
        || (port.bytes().all(|byte| byte.is_ascii_digit()) && port.parse::<u16>().is_ok());
    let loopback = is_loopback(&host);
    let secure = scheme == "https" || (scheme == "http" && loopback);
    // A GitHub solo se le leen datos: nunca es el destino de una petición del asistente.
    let github = host == "github.com" || host.ends_with(".github.com");
    if !(named && port_ok && secure) || github {
        return None;
    }
    let port = if port.is_empty() {
        String::new()
    } else {
        format!(":{port}")
    };
    let origin = format!("{scheme}://{host}{port}");
    // La dirección a la que se envía es la normalizada.
    let path = &rest[authority.len()..];
    Some(Endpoint {
        provider,
        base: format!("{origin}{path}"),
        origin,
        host,
        loopback,
    })
}

/// Un nombre de modelo admisible. Rechaza algo con forma de clave pegada donde no toca: acabaría en `config.toml`.
#[must_use]
pub fn is_model_name(name: &str) -> bool {
    name.len() <= 200
        && name.bytes().all(|byte| byte.is_ascii_graphic())
        && !name.contains(['"', '\\'])
        && !name.starts_with("sk-")
        && !name.starts_with("AIza")
}

impl AiSettings {
    #[must_use]
    pub fn endpoint(&self) -> Option<Endpoint> {
        match self.provider {
            AiProviderKind::Anthropic => endpoint(self.provider, ANTHROPIC_BASE),
            AiProviderKind::OpenAiCompatible => endpoint(self.provider, &self.base_url),
        }
    }

    /// Si los valores se pueden guardar. Una dirección o un modelo vacíos valen: aún sin configurar.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let limit = |value| (1..=MAX_TOKEN_LIMIT).contains(&value);
        is_model_name(&self.model)
            && (self.base_url.is_empty()
                || endpoint(AiProviderKind::OpenAiCompatible, &self.base_url).is_some())
            && (MIN_OUTPUT_TOKENS..=MAX_OUTPUT_TOKENS).contains(&self.max_output_tokens)
            && limit(self.daily_token_limit)
            && limit(self.monthly_token_limit)
            && [self.input_price, self.output_price]
                .iter()
                .all(|price| price.is_none_or(|price| price <= MAX_PRICE))
    }

    /// Coste en microdólares; solo si la persona ha puesto los dos precios.
    #[must_use]
    pub fn cost(&self, input_tokens: u64, output_tokens: u64) -> Option<u64> {
        let total = input_tokens
            .saturating_mul(self.input_price?)
            .saturating_add(output_tokens.saturating_mul(self.output_price?));
        Some(total / 1_000_000)
    }
}

/// Si algo de este repositorio puede enviarse. Excluidos y ocultos, nunca. Los privados (e internos) y los
/// etiquetados `client` o `work`, solo si la persona los ha incluido por su nombre.
#[must_use]
pub fn may_share(
    repo: &Repo,
    rules: &LabelRules,
    hidden: &HiddenOwners,
    included: &[String],
) -> bool {
    if rules.is_excluded(&repo.owner, &repo.name)
        || rules.is_owner_excluded(&repo.owner)
        || hidden.contains(&repo.owner)
    {
        return false;
    }
    let by_default = repo.visibility == Visibility::Public
        && rules.labels_for(&repo.owner, &repo.name).is_empty();
    by_default || {
        let name = full_name(&repo.owner, &repo.name);
        included.iter().any(|each| each.eq_ignore_ascii_case(&name))
    }
}

#[must_use]
pub fn full_name(owner: &str, name: &str) -> String {
    format!("{owner}/{name}")
}

/// Estimación a lo alto: un token por cada tres bytes.
#[must_use]
pub fn estimate_tokens(text: &str) -> u64 {
    tokens_of(text.len())
}

/// Como [`estimate_tokens`], para un texto que llega a trozos.
#[must_use]
pub fn tokens_of(bytes: usize) -> u64 {
    bytes.div_ceil(3) as u64
}

/// Días que se recuerdan: de sobra para sumar un mes.
const MAX_DAYS: usize = 400;

/// Lo gastado en una fecha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DaySpend {
    pub tokens: u64,
    /// La fecha quedaba por delante del reloj: el día real en que se vio, contra el que también cuenta.
    pub noticed_on: Option<i64>,
}

/// Lo gastado, visto desde un momento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spent {
    pub day_tokens: u64,
    pub month_tokens: u64,
}

/// El gasto por fecha (en UTC). No se borra ni se mueve al cambiar el reloj, así que moverlo no devuelve lo gastado.
///
/// - Reloj que retrocede un día: se sigue contando en la fecha más nueva.
/// - Fechas más de un día por delante del reloj (estuvo adelantado): cuentan **además** contra el día y el mes en que se
///   descubren, y solo en ellos; no bloquean indefinidamente.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AiLedger {
    pub days: BTreeMap<i64, DaySpend>,
}

/// El tope diario o el mensual no dan para la petición.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetReached;

fn month_of(day: i64) -> i64 {
    let (year, month) = year_month(day);
    year * 12 + month - 1
}

impl AiLedger {
    /// La fecha en la que se cuenta lo de ahora.
    fn day(&self, now: Timestamp) -> i64 {
        let today = day_number(now);
        if self.days.contains_key(&(today + 1)) {
            today + 1
        } else {
            today
        }
    }

    #[must_use]
    pub fn at(&self, now: Timestamp) -> Spent {
        let day = self.day(now);
        let mut spent = Spent::default();
        for (&date, spend) in &self.days {
            let ahead = date > day;
            // Lo de delante, sin haberse visto aún, cuenta hoy.
            let noticed = spend.noticed_on.unwrap_or(day);
            if date == day || (ahead && noticed == day) {
                spent.day_tokens = spent.day_tokens.saturating_add(spend.tokens);
            }
            let month = month_of(day);
            if (!ahead && month_of(date) == month) || (ahead && month_of(noticed) == month) {
                spent.month_tokens = spent.month_tokens.saturating_add(spend.tokens);
            }
        }
        spent
    }

    /// Aparta lo máximo que puede costar una petición antes de hacerla. Devuelve la fecha en la que queda apartado.
    ///
    /// # Errors
    ///
    /// Si no cabe en el tope diario o en el mensual; entonces no se aparta nada.
    pub fn reserve(
        &mut self,
        tokens: u64,
        settings: &AiSettings,
        now: Timestamp,
    ) -> Result<i64, BudgetReached> {
        let day = self.day(now);
        // Se anota aunque no quepa: si no, las fechas de delante contarían cada día.
        for (_, spend) in self.days.range_mut(day + 1..) {
            spend.noticed_on.get_or_insert(day);
        }
        let spent = self.at(now);
        if spent.day_tokens.saturating_add(tokens) > settings.daily_token_limit
            || spent.month_tokens.saturating_add(tokens) > settings.monthly_token_limit
        {
            return Err(BudgetReached);
        }
        let entry = self.days.entry(day).or_default();
        entry.tokens = entry.tokens.saturating_add(tokens);
        while self.days.len() > MAX_DAYS {
            self.days.pop_first();
        }
        Ok(day)
    }

    /// Cambia lo apartado por lo que de verdad se ha gastado, en la fecha en que se apartó.
    pub fn settle(&mut self, day: i64, reserved: u64, actual: u64) {
        if let Some(spend) = self.days.get_mut(&day) {
            spend.tokens = spend.tokens.saturating_sub(reserved).saturating_add(actual);
        }
    }
}

/// Lo que se recuerda del asistente entre ejecuciones. No tiene dónde guardar claves ni conversaciones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AiState {
    /// Repositorios privados o etiquetados que la persona ha incluido (`propietario/nombre`).
    pub included: Vec<String>,
    /// Destinos a los que ya se ha enviado algo, después de enseñar la vista previa.
    pub acknowledged: Vec<String>,
    /// Destinos cuya vista previa se ha enseñado en la terminal.
    pub previewed: Vec<String>,
    pub ledger: AiLedger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiRole {
    User,
    Assistant,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AiMessage {
    pub role: AiRole,
    pub text: String,
}

/// Sin el texto: una conversación no acaba en un registro por un `{:?}`.
impl std::fmt::Debug for AiMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AiMessage({:?}, {} bytes)", self.role, self.text.len())
    }
}

/// Lo que se pide al modelo. No hay herramientas: el asistente solo puede contestar texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPrompt {
    pub model: String,
    pub system: String,
    pub messages: Vec<AiMessage>,
    pub max_output_tokens: u32,
}

/// Por qué terminó una respuesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiStop {
    Complete,
    /// Llegó al máximo de tokens de salida.
    Truncated,
    /// El modelo se negó a contestar.
    Refused,
    /// La detuvo la persona.
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiUsage {
    pub input: Option<u64>,
    pub output: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModel {
    pub id: String,
    pub name: String,
    pub context_tokens: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::{
        AiLedger, AiProviderKind, AiSettings, BudgetReached, Spent, endpoint, is_model_name,
        may_share,
    };
    use crate::id::{AccountId, RepoId};
    use crate::labels::{Label, LabelRules, Scope};
    use crate::preferences::HiddenOwners;
    use crate::repo::{Repo, Visibility};
    use crate::time::Timestamp;

    #[test]
    fn is_off_and_without_model_by_default() {
        let settings = AiSettings::default();

        assert!(!settings.enabled && settings.model.is_empty() && settings.is_valid());
        assert_eq!(settings.cost(1, 1), None);
    }

    #[test]
    fn only_https_or_this_machine() {
        let parse = |base| endpoint(AiProviderKind::OpenAiCompatible, base);
        for good in [
            "https://api.example.test/v1/",
            "http://localhost:11434/v1",
            "http://127.0.0.1:1234/v1",
            "http://[::1]:8080/v1",
        ] {
            assert!(parse(good).is_some(), "{good}");
        }
        for bad in [
            "http://api.example.test/v1",
            "http://localhost.example.test/v1",
            "http://127.0.0.1.example.test",
            "https://user@api.example.test",
            "http://localhost\\@example.test",
            "https://api.example.test/v1?key=x",
            "ftp://localhost",
            "https://",
            "localhost:11434",
            "https://api.github.com",
            "https://github.com/v1",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        let origin = parse("https://API.example.test:8443/v1").unwrap().origin;
        assert_eq!(origin, "https://api.example.test:8443");
        assert!(!is_model_name(&format!("sk-{}", "x".repeat(10))));
    }

    fn repo(visibility: Visibility) -> Repo {
        Repo {
            id: RepoId(1),
            account_id: AccountId(1),
            owner: "example-org".to_owned(),
            name: "tool".to_owned(),
            visibility,
            default_branch: "main".to_owned(),
            archived: false,
            fork: false,
            last_activity: None,
        }
    }

    #[test]
    fn private_and_labelled_need_to_be_included_and_excluded_never() {
        let none = LabelRules::default();
        let shown = HiddenOwners::default();
        let included = ["Example-Org/Tool".to_owned()];
        let labelled = |label| LabelRules {
            labels: vec![(Scope::Owner("example-org".to_owned()), label)],
            excluded: vec![],
        };

        assert!(may_share(&repo(Visibility::Public), &none, &shown, &[]));
        for private in [Visibility::Private, Visibility::Internal] {
            assert!(!may_share(&repo(private), &none, &shown, &[]));
            assert!(may_share(&repo(private), &none, &shown, &included));
        }
        for label in [Label::Client, Label::Work] {
            let rules = labelled(label);
            assert!(!may_share(&repo(Visibility::Public), &rules, &shown, &[]));
            assert!(may_share(
                &repo(Visibility::Public),
                &rules,
                &shown,
                &included
            ));
        }
        let excluded = LabelRules {
            labels: vec![],
            excluded: vec![Scope::Owner("example-org".to_owned())],
        };
        assert!(!may_share(
            &repo(Visibility::Public),
            &excluded,
            &shown,
            &included
        ));
        let hidden = HiddenOwners(vec!["EXAMPLE-ORG".to_owned()]);
        assert!(!may_share(
            &repo(Visibility::Public),
            &none,
            &hidden,
            &included
        ));
    }

    #[test]
    fn the_limits_cut_and_reset_with_the_day_and_the_month() {
        let settings = AiSettings {
            daily_token_limit: 100,
            monthly_token_limit: 150,
            ..AiSettings::default()
        };
        let day = |day: i64| Timestamp(day * 86_400);
        let mut ledger = AiLedger::default();

        assert_eq!(ledger.reserve(80, &settings, day(20_800)), Ok(20_800));
        assert_eq!(
            ledger.reserve(21, &settings, day(20_800)),
            Err(BudgetReached)
        );
        assert_eq!(ledger.at(day(20_800)).day_tokens, 80);
        ledger.settle(20_800, 80, 30);
        assert_eq!(ledger.at(day(20_800)), spent(30, 30));
        assert_eq!(ledger.reserve(100, &settings, day(20_801)), Ok(20_801));
        // El mensual corta aunque el día esté libre.
        assert_eq!(
            ledger.reserve(30, &settings, day(20_802)),
            Err(BudgetReached)
        );
        // Un día atrás se sigue contando en la fecha más nueva.
        assert_eq!(
            ledger.reserve(1, &settings, day(20_800)),
            Err(BudgetReached)
        );
        assert_eq!(ledger.reserve(100, &settings, day(20_850)), Ok(20_850));
    }

    #[test]
    fn moving_the_clock_gives_nothing_back_and_a_clock_that_was_ahead_does_not_block_for_ever() {
        let settings = AiSettings {
            daily_token_limit: 100,
            monthly_token_limit: 1_000,
            ..AiSettings::default()
        };
        let day = |day: i64| Timestamp(day * 86_400);
        let today = 20_800;

        // Atrasar el reloj un año y volver: lo de hoy sigue gastado.
        let mut ledger = AiLedger::default();
        ledger.reserve(100, &settings, day(today)).unwrap();
        assert_eq!(
            ledger.reserve(1, &settings, day(today - 365)),
            Err(BudgetReached)
        );
        assert_eq!(ledger.reserve(1, &settings, day(today)), Err(BudgetReached));

        // Adelantarlo, gastar y volver: cuenta contra el día en que se vuelve, y solo contra ese.
        let mut ledger = AiLedger::default();
        ledger.reserve(100, &settings, day(today + 900)).unwrap();
        assert_eq!(ledger.reserve(1, &settings, day(today)), Err(BudgetReached));
        assert_eq!(ledger.at(day(today)), spent(100, 100));
        assert_eq!(
            ledger.reserve(100, &settings, day(today + 1)),
            Ok(today + 1)
        );
    }

    fn spent(day_tokens: u64, month_tokens: u64) -> Spent {
        Spent {
            day_tokens,
            month_tokens,
        }
    }

    #[test]
    fn a_trailing_dot_is_the_same_server() {
        let parse = |base| endpoint(AiProviderKind::OpenAiCompatible, base);
        for github in ["https://api.github.com./v1", "https://GitHub.com../v1"] {
            assert!(parse(github).is_none(), "{github}");
        }
        let dotted = parse("https://api.example.test./v1").unwrap();
        assert_eq!(dotted.origin, "https://api.example.test");
        assert_eq!(dotted.base, "https://api.example.test/v1");
        assert!(parse("https://api.example.test:+80/v1").is_none());
    }
}
