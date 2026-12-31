//! Lo único que habla con la red. Leer es siempre `GET` ([`Transport::get`]): [`Session::fetch`] y [`Session::fetch_all`]
//! para la API, [`Session::fetch_log`] para los registros, [`Session::fetch_private`] para lo que no puede quedar guardado
//! y [`Session::fetch_now`] para lo que tiene que ser de ahora mismo. Escribir es solo [`Session::change`], que nunca se
//! repite y solo usa `super::write`.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pluton_application::ports::{FetchError, WriteError};
use pluton_domain::log::LogTail;
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use reqwest::header::{
    ACCEPT, AUTHORIZATION, CONTENT_TYPE, ETAG, HeaderMap, HeaderName, HeaderValue, IF_NONE_MATCH,
    LINK, LOCATION, RETRY_AFTER,
};
use reqwest::redirect::Policy;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, Url};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use tokio::sync::Semaphore;
use tokio::time::Instant;
use zeroize::Zeroizing;

use super::cache::{Cache, Entry, Key};
use super::dto::Retained;
use super::{ClientError, Config, time};

const USER_AGENT: &str = concat!("pluton-control/", env!("CARGO_PKG_VERSION"));
const API_VERSION: (HeaderName, HeaderValue) = (
    HeaderName::from_static("x-github-api-version"),
    HeaderValue::from_static("2022-11-28"),
);
const EXPIRATION: &str = "github-authentication-token-expiration";
/// Los permisos de un token clásico; los demás no la traen, o la traen vacía.
const SCOPES: &str = "x-oauth-scopes";
const REMAINING: &str = "x-ratelimit-remaining";
const RESET: &str = "x-ratelimit-reset";
/// Peticiones simultáneas como mucho: las 4 de la sincronización y sitio para lo que se abra mientras.
pub(super) const CONCURRENCY: usize = 6;
/// Hueco entre peticiones de un mismo token: 750 por minuto, por debajo de las 900 que admite GitHub. Un dato puede costar
/// muchas peticiones, así que se cuentan aquí, una a una.
pub(super) const GAP: Duration = Duration::from_millis(80);
/// Las que pueden salir seguidas sin esperar, tras un rato sin pedir.
const BURST: u32 = 60;
/// Espera ante un límite secundario sin `Retry-After`.
const SECONDARY_WAIT: Duration = Duration::from_mins(1);
/// Espera mínima tras un rechazo por límite, aunque GitHub diga que ya pasó (relojes desajustados).
const MIN_LIMIT_WAIT: Duration = Duration::from_secs(5);
/// Textos con los que GitHub dice que la función no está en el repositorio. Cualquier otro rechazo conserva los datos:
/// «your account has been disabled» no es una función desactivada.
const FEATURE_OFF: [&str; 4] = [
    "disabled for this repository",
    "disabled on this repository",
    "not available for",
    // Los rulesets y la protección de ramas en un privado sin plan de pago.
    "make this repository public to enable this feature",
];
/// Con esto contesta un árbol de un repositorio sin commits.
const NO_COMMITS: &str = "repository is empty";
/// Ninguna cabecera puede bloquear el cliente más de esto.
const MAX_BLOCK: Duration = Duration::from_hours(1);
const MAX_ERROR_BODY: usize = 64 * 1024;
pub(super) const JSON: &str = "application/vnd.github+json";
/// El contenido tal cual, sin envolverlo en JSON ni en base64 (más copias que borrar).
pub(super) const RAW: &str = "application/vnd.github.raw+json";
/// Lo que ocupa una entrada de la caché aparte de sus textos (hueco del mapa, cabecera del `Arc`, dirección).
const ENTRY_OVERHEAD: usize = 384;
/// Tamaño de página que se pide al paginar.
pub(super) const PER_PAGE: usize = 100;

/// Contenido de una respuesta.
pub(super) trait Payload: DeserializeOwned + Retained + Send + Sync + 'static {
    /// Número de elementos, para acotar la caché y reconocer una página llena.
    fn items(&self) -> usize {
        1
    }
}

impl<T: DeserializeOwned + Retained + Send + Sync + 'static> Payload for Vec<T> {
    fn items(&self) -> usize {
        self.len()
    }
}

/// Qué se está pidiendo, para interpretar un rechazo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// Un dato de un repositorio. Las negativas se recuerdan un tiempo sin volver a preguntar.
    RepoData,
    /// Cualquier otra consulta, sin memoria.
    Query,
    /// Algo que puede no existir (un propietario, un paso en marcha): su 404 es «no disponible». En las demás, un 404
    /// sin explicación puede ser falta de permiso y es «sin permiso».
    Lookup,
}

/// Para quien solo lee la primera página: cuánto vale sin preguntar y cuándo, aun así, hay que preguntar.
struct Single<T> {
    max_age: Duration,
    /// El contenido puede cambiar en cualquier momento: no se reutiliza.
    changing: fn(&T) -> bool,
}

pub(super) struct Page<T> {
    pub(super) data: Arc<T>,
    pub(super) next: Option<Url>,
    pub(super) expires_at: Option<Timestamp>,
    /// Es la misma respuesta que ya se tenía.
    pub(super) unchanged: bool,
}

pub(super) struct Transport {
    api: Client,
    /// Aparte, para que las descargas de registros no puedan heredar nada de la API.
    download: OnceLock<Client>,
    /// Los paquetes: sin plazo para la descarga entera, solo para un silencio.
    assets: OnceLock<Client>,
    base: Url,
    config: Config,
    cache: Mutex<Cache>,
    /// Por huella de token: hasta cuándo no se puede volver a pedir.
    blocked: Mutex<HashMap<u64, Instant>>,
    /// Por huella de token: cuándo le tocaría a la siguiente si fueran todas espaciadas. Con el reloj de quien espera:
    /// con otro, los turnos se irían acumulando.
    paced: Mutex<HashMap<u64, tokio::time::Instant>>,
    /// La última vez que ni repitiendo hubo conexión: entonces no se espera otra vez por cada petición.
    offline: Mutex<Option<Instant>>,
    /// Con semilla aleatoria: la huella identifica el token sin guardarlo.
    hasher: RandomState,
    permits: Semaphore,
    /// Para avisar una sola vez de una caducidad ilegible.
    warned_expiry: AtomicBool,
}

/// Cómo se escribe. Falta `DELETE` a propósito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verb {
    Post,
    Put,
    Patch,
}

/// Los motivos de un error de GitHub, en minúsculas. Solo sus textos: el cuerpo trae también la dirección de la
/// documentación, que nombra la operación y confundiría.
fn reasons(received: &[u8]) -> String {
    let Ok(error) = serde_json::from_slice::<serde_json::Value>(received) else {
        return String::new();
    };
    let listed = error["errors"].as_array().into_iter().flatten();
    std::iter::once(&error)
        .chain(listed)
        .filter_map(|each| each["message"].as_str().or_else(|| each.as_str()))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Una escritura que GitHub rechazó. El texto, en minúsculas y solo para clasificarla.
pub(super) struct Refused {
    pub(super) status: u16,
    pub(super) message: String,
}

/// Un token listo para usar.
pub(super) struct Session<'a> {
    /// Un token clásico: GitHub dice qué permisos tiene.
    classic: bool,
    app_user: bool,
    transport: &'a Transport,
    fingerprint: u64,
    /// `None` en lo que se pide sin identificarse.
    authorization: Option<HeaderValue>,
}

/// Los candados solo protegen datos sustituibles: un envenenamiento no impide seguir.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(error: SyncError) -> FetchError {
    FetchError::Failed(error)
}

pub(super) fn invalid() -> FetchError {
    failed(SyncError::InvalidResponse)
}

/// Un plazo agotado con la conexión ya hecha es lentitud; sin conectar, fallo de red.
fn network(error: reqwest::Error) -> FetchError {
    // La dirección no hace falta para clasificarlo.
    let error = error.without_url();
    failed(if error.is_timeout() && !error.is_connect() {
        SyncError::Slow
    } else {
        SyncError::Network
    })
}

fn client(config: &Config) -> Result<Client, ClientError> {
    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .redirect(Policy::none())
        .referer(false)
        .https_only(!config.insecure)
        .connect_timeout(config.connect_timeout)
        .timeout(config.timeout);
    if config.insecure {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|_| ClientError)
}

/// Como [`client`], pero una descarga larga no se corta mientras sigan llegando datos.
fn assets_client(config: &Config) -> Result<Client, ClientError> {
    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .redirect(Policy::none())
        .referer(false)
        .https_only(!config.insecure)
        .connect_timeout(config.connect_timeout)
        .read_timeout(config.timeout);
    if config.insecure {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|_| ClientError)
}

/// Los que casi nunca hacen falta se crean al usarlos: cada uno carga los certificados del sistema.
fn on_demand<'a>(
    slot: &'a OnceLock<Client>,
    config: &Config,
    create: fn(&Config) -> Result<Client, ClientError>,
) -> Result<&'a Client, FetchError> {
    if let Some(client) = slot.get() {
        return Ok(client);
    }
    let client = create(config).map_err(|_| failed(SyncError::Network))?;
    Ok(slot.get_or_init(|| client))
}

/// Cuánto se da por hecho que no hay red.
const OFFLINE: Duration = Duration::from_secs(30);
/// Saltos como mucho hasta llegar al archivo.
const ASSET_HOPS: usize = 3;

impl Transport {
    /// Un archivo público de una publicación, **sin** token. La primera dirección la compone la aplicación; las
    /// redirecciones solo se siguen a los servidores de descargas de GitHub.
    pub(super) async fn asset(
        &self,
        segments: &[&str],
        max: u64,
        mut sink: impl FnMut(&[u8]) -> bool + Send,
    ) -> Result<(), FetchError> {
        let mut url = Url::parse(self.config.web).map_err(|_| invalid())?;
        url.path_segments_mut()
            .map_err(|()| invalid())?
            .pop_if_empty()
            .extend(segments);
        let assets = on_demand(&self.assets, &self.config, assets_client)?;
        for _ in 0..=ASSET_HOPS {
            let mut response = Transport::get(assets, url).send().await.map_err(network)?;
            let status = response.status();
            if status.is_redirection() {
                url = header(response.headers(), LOCATION.as_str())
                    .and_then(|target| download_target(target, self.config.insecure))
                    .filter(|target| {
                        target
                            .host_str()
                            .is_some_and(|host| self.config.download_hosts.contains(&host))
                    })
                    .ok_or_else(invalid)?;
                continue;
            }
            match status {
                StatusCode::OK => {}
                StatusCode::NOT_FOUND | StatusCode::GONE => return Err(FetchError::Unavailable),
                _ => return Err(failed(SyncError::Server)),
            }
            if response.content_length().is_some_and(|len| len > max) {
                return Err(invalid());
            }
            let mut received = 0_u64;
            while let Some(chunk) = response.chunk().await.map_err(network)? {
                received = received.saturating_add(chunk.len() as u64);
                if received > max {
                    return Err(invalid());
                }
                if !sink(&chunk) {
                    return Ok(());
                }
            }
            return Ok(());
        }
        Err(invalid())
    }

    pub(super) fn new(config: Config) -> Result<Self, ClientError> {
        Ok(Self {
            api: client(&config)?,
            download: OnceLock::new(),
            assets: OnceLock::new(),
            base: Url::parse(config.base).map_err(|_| ClientError)?,
            cache: Mutex::new(Cache::new(config.cache_entries, config.cache_bytes)),
            blocked: Mutex::default(),
            paced: Mutex::default(),
            offline: Mutex::default(),
            hasher: RandomState::new(),
            permits: Semaphore::new(CONCURRENCY),
            warned_expiry: AtomicBool::new(false),
            config,
        })
    }

    #[cfg(test)]
    pub(super) fn cache_usage(&self) -> (usize, usize) {
        lock(&self.cache).usage()
    }

    pub(super) fn session(&self, token: &SecretString) -> Result<Session<'_>, FetchError> {
        // Un token con caracteres que no caben en una cabecera no puede ser válido.
        let mut authorization = HeaderValue::try_from(format!("Bearer {}", token.expose_secret()))
            .map_err(|_| failed(SyncError::Unauthorized))?;
        authorization.set_sensitive(true);
        Ok(Session {
            // Los tokens de usuario de una GitHub App empiezan así.
            app_user: token.expose_secret().starts_with("ghu_"),
            classic: token.expose_secret().starts_with("ghp_"),
            transport: self,
            fingerprint: self.hasher.hash_one(token.expose_secret()),
            authorization: Some(authorization),
        })
    }

    /// Sin token: para lo público de la propia aplicación y la base de avisos. Tiene sus propios límites.
    pub(super) fn anonymous(&self) -> Session<'_> {
        Session {
            app_user: false,
            classic: false,
            transport: self,
            fingerprint: self.hasher.hash_one(""),
            authorization: None,
        }
    }

    /// La única lectura que existe en el cliente.
    fn get(client: &Client, url: Url) -> RequestBuilder {
        client.request(Method::GET, url)
    }

    /// Dirección de la API. Cada segmento se codifica, así que no puede cambiar la ruta.
    pub(super) fn url(&self, segments: &[&str], query: &[(&str, &str)]) -> Result<Url, FetchError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| invalid())?
            .pop_if_empty()
            .extend(segments);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Ok(url)
    }

    /// La página siguiente, solo si sigue en el mismo servidor y protocolo.
    fn next_page(&self, headers: &HeaderMap) -> Result<Option<Url>, FetchError> {
        let mut next = None;
        for value in headers.get_all(LINK) {
            let value = value.to_str().map_err(|_| invalid())?;
            let target = next_link(value).map_err(|()| invalid())?;
            next = next.or(target);
        }
        let Some(target) = next else {
            return Ok(None);
        };
        let url = Url::parse(target).map_err(|_| invalid())?;
        let same_server = url.origin() == self.base.origin()
            && url.username().is_empty()
            && url.password().is_none();
        same_server.then_some(Some(url)).ok_or_else(invalid)
    }

    /// Una caducidad que no se entiende no es «sin caducidad»: queda avisado, sin el valor.
    fn expiry(&self, headers: &HeaderMap) -> Option<Timestamp> {
        let value = headers.get(EXPIRATION)?;
        let parsed = value.to_str().ok().and_then(time::parse);
        if parsed.is_none() && !self.warned_expiry.swap(true, Ordering::Relaxed) {
            tracing::warn!("the token expiry sent by GitHub could not be read");
        }
        parsed
    }
}

/// El destino con `rel=next` de una cabecera `Link` (RFC 8288). Error si no se entiende: seguir como si no hubiera
/// más páginas daría una lista a medias por completa.
fn next_link(header: &str) -> Result<Option<&str>, ()> {
    let mut rest = header.trim();
    let mut next = None;
    loop {
        let (target, mut params) = rest
            .strip_prefix('<')
            .and_then(|link| link.split_once('>'))
            .ok_or(())?;
        let mut rel = None;
        params = params.trim_start();
        while let Some(param) = params.strip_prefix(';') {
            let end = param.find(['=', ';', ',']).unwrap_or(param.len());
            let (name, mut tail) = param.split_at(end);
            let mut value = "";
            if let Some(raw) = tail.strip_prefix('=') {
                let raw = raw.trim_start();
                (value, tail) = match raw.strip_prefix('"') {
                    Some(quoted) => quoted.split_once('"').ok_or(())?,
                    None => raw.split_at(raw.find([';', ',']).unwrap_or(raw.len())),
                };
            }
            if name.trim().eq_ignore_ascii_case("rel") {
                rel = rel.or(Some(value.trim()));
            }
            params = tail.trim_start();
        }
        let rel = rel.filter(|rel| !rel.is_empty()).ok_or(())?;
        let is_next = rel
            .split_ascii_whitespace()
            .any(|token| token.eq_ignore_ascii_case("next"));
        if is_next {
            next = next.or(Some(target));
        }
        if params.is_empty() {
            return Ok(next);
        }
        rest = params.strip_prefix(',').ok_or(())?.trim_start();
    }
}

async fn body(mut response: Response, max: usize) -> Result<Vec<u8>, FetchError> {
    if response
        .content_length()
        .is_some_and(|len| len > max as u64)
    {
        return Err(invalid());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if body.len() + chunk.len() > max {
            return Err(invalid());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Cuánto falta para `x-ratelimit-reset`.
fn until_reset(headers: &HeaderMap) -> Option<Duration> {
    let reset: u64 = header(headers, RESET)?.parse().ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Some(Duration::from_secs(reset).saturating_sub(now))
}

#[derive(serde::Deserialize)]
struct ErrorBody {
    #[serde(default)]
    message: String,
}

impl Session<'_> {
    fn block(&self, wait: Duration) {
        let until = Instant::now() + wait.min(MAX_BLOCK);
        lock(&self.transport.blocked)
            .entry(self.fingerprint)
            .and_modify(|known| *known = (*known).max(until))
            .or_insert(until);
    }

    fn offline(&self) -> bool {
        lock(&self.transport.offline).is_some_and(|at| at.elapsed() < OFFLINE)
    }

    fn check_limit(&self) -> Result<(), FetchError> {
        let blocked = lock(&self.transport.blocked);
        match blocked.get(&self.fingerprint) {
            Some(&until) if until > Instant::now() => Err(failed(SyncError::RateLimited)),
            _ => Ok(()),
        }
    }

    /// Reserva su turno: cuánto falta para él.
    pub(super) fn turn(&self) -> Duration {
        let gap = self.transport.config.gap;
        let now = tokio::time::Instant::now();
        let mut paced = lock(&self.transport.paced);
        let slot = paced.entry(self.fingerprint).or_insert(now);
        *slot = (*slot).max(now) + gap;
        let next = *slot;
        drop(paced);
        next.duration_since(now).saturating_sub(gap * BURST)
    }

    async fn wait_turn(&self) -> Result<(), FetchError> {
        self.check_limit()?;
        let wait = self.turn();
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
            // Mientras tanto otra puede haber topado con el límite.
            self.check_limit()?;
        }
        Ok(())
    }

    fn signed(&self, request: RequestBuilder, accept: &'static str) -> RequestBuilder {
        let request = request
            .header(ACCEPT, accept)
            .header(API_VERSION.0, API_VERSION.1);
        match &self.authorization {
            Some(authorization) => request.header(AUTHORIZATION, authorization.clone()),
            None => request,
        }
    }

    /// Si es un rechazo por límite, deja de pedir el tiempo que toque.
    fn is_limited(&self, status: StatusCode, headers: &HeaderMap, message: &str) -> bool {
        let retry_after = header(headers, RETRY_AFTER.as_str())
            .and_then(|value| value.parse().ok())
            .map(Duration::from_secs);
        let exhausted = header(headers, REMAINING) == Some("0");
        let limited = status == StatusCode::TOO_MANY_REQUESTS
            || (status == StatusCode::FORBIDDEN
                && (retry_after.is_some()
                    || exhausted
                    || message.contains("rate limit")
                    || message.contains("abuse detection")));
        if limited {
            let reset = exhausted.then(|| until_reset(headers)).flatten();
            let wait = retry_after.or(reset).unwrap_or(SECONDARY_WAIT);
            self.block(wait.max(MIN_LIMIT_WAIT));
        }
        limited
    }

    /// Una lectura de ahora mismo, sin la caché ni para leer ni para guardar, y los permisos del token si es clásico.
    pub(super) async fn fetch_now<T: DeserializeOwned>(
        &self,
        url: Url,
    ) -> Result<(T, Option<Vec<String>>), FetchError> {
        let transport = self.transport;
        let _permit = transport.permits.acquire().await.map_err(|_| invalid())?;
        let response = self.send(url, JSON, None).await?;
        if response.status() != StatusCode::OK {
            return Err(self.refusal(response, Target::Lookup).await);
        }
        let scopes: Vec<String> = header(response.headers(), SCOPES)
            .unwrap_or_default()
            .split(',')
            .map(|scope| scope.trim().to_owned())
            .filter(|scope| !scope.is_empty())
            .collect();
        let bytes = body(response, transport.config.max_response).await?;
        let data = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        Ok((data, (self.classic || !scopes.is_empty()).then_some(scopes)))
    }

    /// Escribe en GitHub, **una sola vez**: una escritura que se queda sin respuesta puede haberse hecho, y repetirla la
    /// haría dos veces. El rechazo vuelve dentro del `Ok`, para que lo interprete quien sabe qué pidió.
    pub(super) async fn change(
        &self,
        verb: Verb,
        url: Url,
        content: &serde_json::Value,
    ) -> Result<Result<Vec<u8>, Refused>, WriteError> {
        let transport = self.transport;
        let _permit = transport.permits.acquire().await.map_err(|_| invalid())?;
        self.wait_turn().await?;
        let method = match verb {
            Verb::Post => Method::POST,
            Verb::Put => Method::PUT,
            Verb::Patch => Method::PATCH,
        };
        let request = self
            .signed(transport.api.request(method, url), JSON)
            .header(CONTENT_TYPE, "application/json")
            .body(content.to_string());
        let response = request.send().await.map_err(|error| {
            // Sin llegar a conectar no salió nada; después, no se sabe.
            if error.is_connect() || error.is_builder() {
                WriteError::Fetch(network(error))
            } else {
                WriteError::Uncertain
            }
        })?;
        let status = response.status();
        let headers = response.headers().clone();
        let received = body(response, MAX_ERROR_BODY).await;
        if status.is_success() {
            // Hecho está, aunque no se pueda leer lo que contesta.
            return Ok(Ok(received.unwrap_or_default()));
        }
        // Un error del servidor puede llegar después de haberlo hecho.
        if status.is_server_error() {
            return Err(WriteError::Uncertain);
        }
        let received = received.unwrap_or_default();
        let whole = String::from_utf8_lossy(&received).to_ascii_lowercase();
        if self.is_limited(status, &headers, &whole) {
            return Err(failed(SyncError::RateLimited).into());
        }
        if status == StatusCode::UNAUTHORIZED {
            return Err(failed(SyncError::Unauthorized).into());
        }
        Ok(Err(Refused {
            status: status.as_u16(),
            message: reasons(&received),
        }))
    }

    /// Si GitHub dice qué permisos tiene el token.
    pub(super) fn is_classic(&self) -> bool {
        self.classic
    }

    /// Envía una lectura a la API y respeta lo que diga de sus límites.
    async fn send(
        &self,
        url: Url,
        accept: &'static str,
        etag: Option<&HeaderValue>,
    ) -> Result<Response, FetchError> {
        self.wait_turn().await?;
        let mut request = self.signed(Transport::get(&self.transport.api, url), accept);
        if let Some(etag) = etag {
            request = request.header(IF_NONE_MATCH, etag.clone());
        }
        let again = request.try_clone();
        let response = match (request.send().await, again) {
            // Tras un rato en la bandeja o al salir de la suspensión, la primera petición suele caer en una conexión
            // que ya no existe. Es un GET: se repite una vez antes de decir que no hay red.
            (Err(error), Some(again)) if !error.is_timeout() && !self.offline() => {
                tokio::time::sleep(self.transport.config.retry_wait).await;
                self.check_limit()?;
                let sent = again.send().await;
                *lock(&self.transport.offline) = sent.is_err().then(Instant::now);
                sent
            }
            (sent, _) => sent,
        }
        .map_err(network)?;
        let headers = response.headers();
        if header(headers, REMAINING) == Some("0")
            && let Some(wait) = until_reset(headers)
        {
            self.block(wait);
        }
        Ok(response)
    }

    /// Qué significa una respuesta que no es 200 ni 304.
    async fn refusal(&self, response: Response, target: Target) -> FetchError {
        let status = response.status();
        let headers = response.headers().clone();
        let body = body(response, MAX_ERROR_BODY).await;
        let message = body
            .as_ref()
            .ok()
            .and_then(|bytes| serde_json::from_slice::<ErrorBody>(bytes).ok())
            .map_or_default(|error| error.message.to_ascii_lowercase());

        if self.is_limited(status, &headers, &message) {
            return failed(SyncError::RateLimited);
        }
        let feature_off = FEATURE_OFF.iter().any(|text| message.contains(text));
        match status {
            StatusCode::UNAUTHORIZED => failed(SyncError::Unauthorized),
            StatusCode::CONFLICT if message.contains(NO_COMMITS) => FetchError::Unavailable,
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND if feature_off => FetchError::Unavailable,
            // Sin el texto no se sabe qué rechazo es.
            StatusCode::FORBIDDEN => body.err().unwrap_or(FetchError::NoPermission),
            // Así responde a un commit que no existe.
            StatusCode::UNPROCESSABLE_ENTITY if message.starts_with("no commit found") => {
                FetchError::Unavailable
            }
            StatusCode::NOT_FOUND | StatusCode::GONE if target == Target::Lookup => {
                FetchError::Unavailable
            }
            StatusCode::NOT_FOUND
            | StatusCode::GONE
            | StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS => FetchError::NoPermission,
            status if status.is_server_error() => failed(SyncError::Server),
            _ => invalid(),
        }
    }

    /// Una respuesta de la API, revalidada con `ETag` si ya se tenía.
    pub(super) async fn fetch<T: Payload>(
        &self,
        url: Url,
        target: Target,
    ) -> Result<Page<T>, FetchError> {
        self.answer(url, target, None).await
    }

    /// Como [`Self::fetch`] para quien solo lee esta página: si se confirmó hace menos de `max_age` y no es
    /// `changing` no se pregunta, y llena también se guarda (que aparezca otra detrás no importa).
    pub(super) async fn fetch_single<T: Payload>(
        &self,
        url: Url,
        target: Target,
        max_age: Duration,
        changing: fn(&T) -> bool,
    ) -> Result<Page<T>, FetchError> {
        let single = Single { max_age, changing };
        self.answer(url, target, Some(single)).await
    }

    /// Si es la sesión de una GitHub App, los repositorios salen de sus instalaciones.
    pub(super) fn is_app_user(&self) -> bool {
        self.app_user
    }

    /// La próxima [`Self::fetch_single`] de esta dirección preguntará, sea cual sea su plazo.
    pub(super) fn expire(&self, url: &Url) {
        lock(&self.transport.cache).expire(&(self.fingerprint, url.as_str().to_owned()));
    }

    async fn answer<T: Payload>(
        &self,
        url: Url,
        target: Target,
        single: Option<Single<T>>,
    ) -> Result<Page<T>, FetchError> {
        let transport = self.transport;
        let key: Key = (self.fingerprint, url.as_str().to_owned());
        let cached = lock(&transport.cache).get(&key);
        let stored = match cached {
            Some(Entry::Refused { error, until }) if until > Instant::now() => return Err(error),
            Some(Entry::Stored {
                etag,
                value,
                next,
                expires_at,
                checked,
            }) => match value.downcast::<T>() {
                Ok(data)
                    if single.as_ref().is_some_and(|single| {
                        checked.is_some_and(|at| at.elapsed() < single.max_age)
                            && !(single.changing)(&data)
                    }) =>
                {
                    return Ok(Page {
                        data,
                        next,
                        expires_at,
                        unchanged: true,
                    });
                }
                Ok(data) => Some((etag, data, next, expires_at)),
                Err(_) => None,
            },
            _ => None,
        };

        // El semáforo nunca se cierra.
        let _permit = transport.permits.acquire().await.map_err(|_| invalid())?;
        let response = self
            .send(url.clone(), JSON, stored.as_ref().map(|(etag, ..)| etag))
            .await?;
        let headers = response.headers();
        let expires_at = transport.expiry(headers);
        match response.status() {
            StatusCode::OK => {
                // Copiado: el valor recibido es una vista del búfer de lectura y guardarlo lo retendría entero.
                let etag = headers
                    .get(ETAG)
                    .and_then(|etag| HeaderValue::try_from(etag.as_bytes()).ok());
                let next = transport.next_page(headers)?;
                let bytes = body(response, transport.config.max_response).await?;
                let data: Arc<T> = Arc::new(serde_json::from_slice(&bytes).map_err(|_| invalid())?);
                // Una última página llena puede tener pronto una siguiente sin que cambie su contenido.
                let may_grow = single.is_none() && next.is_none() && data.items() >= PER_PAGE;
                // Lo que queda en memoria no es el cuerpo recibido, sino los pocos campos que se leen de él.
                let retained = weight(&key)
                    + size_of::<T>()
                    + data.heap()
                    + etag.as_ref().map_or(0, HeaderValue::len)
                    + next.as_ref().map_or(0, |next| next.as_str().len());
                match etag.filter(|_| !may_grow) {
                    Some(etag) => {
                        let entry = Entry::Stored {
                            etag,
                            value: Arc::clone(&data) as _,
                            next: next.clone(),
                            expires_at,
                            checked: Some(Instant::now()),
                        };
                        lock(&transport.cache).insert(key, entry, retained);
                    }
                    None => lock(&transport.cache).remove(&key),
                }
                Ok(Page {
                    data,
                    next,
                    expires_at,
                    unchanged: false,
                })
            }
            StatusCode::NOT_MODIFIED => {
                let (_, data, next, cached_expiry) = stored.ok_or_else(invalid)?;
                lock(&transport.cache).confirm(&key, Instant::now());
                Ok(Page {
                    unchanged: true,
                    data,
                    next: transport.next_page(headers)?.or(next),
                    expires_at: expires_at.or(cached_expiry),
                })
            }
            _ => {
                let error = self.refusal(response, target).await;
                let ttl = match error {
                    FetchError::Unavailable => Some(transport.config.unavailable_ttl),
                    FetchError::NoPermission => Some(transport.config.forbidden_ttl),
                    FetchError::Failed(_) => None,
                };
                if let Some(ttl) = ttl.filter(|_| target == Target::RepoData) {
                    let until = Instant::now() + ttl;
                    let retained = weight(&key);
                    lock(&transport.cache).insert(key, Entry::Refused { error, until }, retained);
                }
                Err(error)
            }
        }
    }

    /// Un contenido que puede llevar secretos (un archivo, el mensaje de un commit): nunca entra en la caché y sus bytes
    /// se borran al soltarlos. `None` si pasa de `max`, sin leer el resto.
    pub(super) async fn fetch_private(
        &self,
        url: Url,
        accept: &'static str,
        max: usize,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, FetchError> {
        let _permit = self
            .transport
            .permits
            .acquire()
            .await
            .map_err(|_| invalid())?;
        let mut response = self.send(url, accept, None).await?;
        if response.status() != StatusCode::OK {
            return Err(self.refusal(response, Target::Lookup).await);
        }
        if response
            .content_length()
            .is_some_and(|len| len > max as u64)
        {
            return Ok(None);
        }
        // Reservado de una vez: al crecer quedarían copias sin borrar.
        let mut body = Zeroizing::new(Vec::with_capacity(max));
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len() + chunk.len() > max {
                return Ok(None);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Some(body))
    }

    /// Todas las páginas. Si hay más que el tope, es un error: datos a medias parecerían completos.
    ///
    /// `pinned` son parámetros que deben ir en todas las páginas, diga lo que diga `Link`.
    pub(super) async fn fetch_all<T: Payload>(
        &self,
        mut url: Url,
        pinned: &[(&str, &str)],
        target: Target,
    ) -> Result<Vec<Arc<T>>, FetchError> {
        let mut pages = Vec::new();
        let mut current = target;
        loop {
            let page = self.fetch::<T>(url, current).await?;
            // Solo se recuerda la negativa de la primera página.
            if current == Target::RepoData {
                current = Target::Query;
            }
            pages.push(page.data);
            let Some(next) = page.next else {
                return Ok(pages);
            };
            if pages.len() >= self.transport.config.max_pages {
                return Err(invalid());
            }
            url = pin(next, pinned);
        }
    }

    /// El final de un registro en texto plano. GitHub redirige a una dirección firmada: se descarga **sin** el token.
    pub(super) async fn fetch_log(&self, url: Url) -> Result<LogTail, FetchError> {
        let transport = self.transport;
        let _permit = transport.permits.acquire().await.map_err(|_| invalid())?;
        let response = self.send(url, JSON, None).await?;
        let response = match response.status() {
            StatusCode::OK => response,
            status if status.is_redirection() => {
                let target = header(response.headers(), LOCATION.as_str())
                    .and_then(|target| download_target(target, transport.config.insecure))
                    .ok_or_else(invalid)?;
                let client = on_demand(&transport.download, &transport.config, client)?;
                let download = Transport::get(client, target)
                    .send()
                    .await
                    .map_err(network)?;
                match download.status() {
                    StatusCode::OK => download,
                    StatusCode::NOT_FOUND | StatusCode::GONE => {
                        return Err(FetchError::Unavailable);
                    }
                    _ => return Err(failed(SyncError::Server)),
                }
            }
            // Caducado: GitHub ya no lo guarda.
            StatusCode::GONE => return Err(FetchError::Unavailable),
            _ => return Err(self.refusal(response, Target::Lookup).await),
        };
        tail(
            response,
            transport.config.max_log,
            transport.config.max_log_download,
        )
        .await
    }
}

/// Los últimos `keep` bytes, desde un principio de línea. No retiene en memoria mucho más que eso; más de `max` no se
/// descarga.
async fn tail(mut response: Response, keep: usize, max: usize) -> Result<LogTail, FetchError> {
    if response
        .content_length()
        .is_some_and(|len| len > max as u64)
    {
        return Err(FetchError::Unavailable);
    }
    // Un byte de más dice si el final empieza justo en una línea.
    let window = keep.saturating_add(1);
    let mut kept = Vec::new();
    let mut received = 0_usize;
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        received = received.saturating_add(chunk.len());
        if received > max {
            return Err(FetchError::Unavailable);
        }
        kept.extend_from_slice(&chunk);
        // Con holgura, para no mover el contenido en cada trozo.
        if kept.len() > window.saturating_mul(2) {
            kept.drain(..kept.len() - window);
        }
    }
    let truncated = received > keep;
    if truncated {
        kept.drain(..kept.len().saturating_sub(window));
        // Se quita la línea cortada; si todo es una sola, solo los bytes sueltos de un carácter.
        let start = kept
            .iter()
            .position(|&byte| byte == b'\n')
            .map(|end| end + 1)
            .filter(|&start| start < kept.len())
            .unwrap_or_else(|| {
                1 + kept
                    .iter()
                    .skip(1)
                    .take_while(|&&byte| byte & 0b1100_0000 == 0b1000_0000)
                    .count()
            });
        kept.drain(..start.min(kept.len()));
    }
    Ok(LogTail {
        text: String::from_utf8_lossy(&kept).into_owned(),
        truncated,
    })
}

/// Peso mínimo de una entrada: su clave y las estructuras que la sostienen.
fn weight(key: &Key) -> usize {
    ENTRY_OVERHEAD + key.1.len()
}

/// La dirección de descarga de un registro: solo HTTPS (salvo en las pruebas) y sin credenciales.
fn download_target(location: &str, insecure: bool) -> Option<Url> {
    Url::parse(location).ok().filter(|url| {
        (url.scheme() == "https" || (insecure && url.scheme() == "http"))
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// Sustituye en `url` los parámetros fijados.
fn pin(mut url: Url, pinned: &[(&str, &str)]) -> Url {
    if pinned.is_empty() {
        return url;
    }
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(name, _)| pinned.iter().all(|(pin, _)| name != pin))
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(kept)
        .extend_pairs(pinned);
    url
}

#[cfg(test)]
mod tests {
    use super::{Transport, download_target, next_link, pin};
    use crate::github::Config;
    use reqwest::Url;
    use secrecy::SecretString;

    #[test]
    fn the_token_header_is_marked_as_sensitive() {
        let transport = Transport::new(Config::default()).unwrap();
        let session = transport
            .session(&SecretString::from("example-token"))
            .unwrap();

        let authorization = session.authorization.unwrap();
        assert!(authorization.is_sensitive());
        assert_eq!(format!("{authorization:?}"), "Sensitive");
        assert!(transport.anonymous().authorization.is_none());
        assert!(
            transport
                .session(&SecretString::from("two\nlines"))
                .is_err()
        );
    }

    #[test]
    fn pinned_parameters_replace_whatever_the_link_says() {
        let url = Url::parse("https://api.github.com/x?page=2&hide_secret=false").unwrap();

        let pinned = pin(url, &[("hide_secret", "true")]);

        assert_eq!(pinned.query(), Some("page=2&hide_secret=true"));
    }

    #[test]
    fn logs_are_only_downloaded_over_https() {
        assert!(download_target("https://example.test/log?sig=x", false).is_some());
        for location in [
            "http://example.test/log",
            "ftp://example.test/log",
            "https://user:pass@example.test/log",
            "/relative/path",
            "",
        ] {
            assert!(download_target(location, false).is_none(), "{location}");
        }
    }

    #[test]
    fn reads_every_way_of_writing_rel_next() {
        for header in [
            r#"<https://a.test/2>; rel="next""#,
            "<https://a.test/2>; rel=next",
            r#"<https://a.test/2>;REL="NEXT""#,
            r#"<https://a.test/2>; title="a, b; c"; rel="prev Next""#,
            r#"<https://a.test/1>; rel="prev", <https://a.test/2>; rel="next""#,
            "<https://a.test/2>; rel=next, <https://a.test/9>; rel=last",
        ] {
            assert_eq!(next_link(header), Ok(Some("https://a.test/2")), "{header}");
        }
        assert_eq!(next_link(r#"<https://a.test/1>; rel="last""#), Ok(None));
        assert_eq!(next_link("<https://a.test/1>; rel=nextish"), Ok(None));
    }

    #[test]
    fn a_link_that_is_not_understood_is_an_error() {
        for header in [
            "",
            "garbage",
            r#"https://a.test/2; rel="next""#,
            "<https://a.test/2>",
            r#"<https://a.test/2; rel="next""#,
            r#"<https://a.test/2>; rel="next"#,
            r#"<https://a.test/2>; rel="""#,
            r#"<https://a.test/2> rel="next""#,
            r#"<https://a.test/2>; rel="next","#,
        ] {
            assert_eq!(next_link(header), Err(()), "{header}");
        }
    }

    #[test]
    fn a_segment_cannot_change_the_path() {
        let transport = Transport::new(Config::default()).unwrap();

        let url = transport.url(&["repos", "a/b?c#d"], &[]).unwrap();

        assert_eq!(url.as_str(), "https://api.github.com/repos/a%2Fb%3Fc%23d");
    }
}
