//! «Conectar con GitHub»: la sesión de una GitHub App obtenida con el *device flow*, como alternativa al token personal.
//!
//! En el llavero, la entrada de cada propietario conectado así lleva solo una marca; la sesión (acceso y renovación,
//! comunes a todos) va en una entrada reservada. [`AppSecrets`] la resuelve y la renueva, así que el resto de la
//! aplicación sigue pidiendo «el token de este propietario». Nunca hay secreto de cliente ni clave privada.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pluton_domain::access::AccessState;
use pluton_domain::account::Account;
use pluton_domain::id::AccountId;
use pluton_domain::link::GitHubUrl;
use pluton_domain::time::Timestamp;
use secrecy::{ExposeSecret, SecretString};
use tokio::sync::RwLock;

use crate::accounts::{ConnectAccount, ConnectedAccount};
use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    AppInstallation, Clock, ConfigRepository, DataError, DataRepository, IdentityProvider,
    InstallationSource, RepoSource, SecretError, SecretStore,
};

/// Lo que se guarda como «token» de un propietario conectado con la aplicación. No tiene forma de token.
pub const MARKER: &str = "github-app:user";
/// La sesión entera. `@` no puede aparecer en el nombre de un propietario.
const SESSION: &str = "@github-app";
/// No existe en el llavero: pedirla es pedir un acceso vigente.
const ACCESS: &str = "@github-app-access";
/// Se renueva cuando le queda menos que esto.
const RENEW_BEFORE: Duration = Duration::from_mins(5);
/// GitHub pide esperar al menos esto entre preguntas.
const MIN_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("GitHub could not be reached")]
    Network,
    /// El *client ID* no vale o la aplicación no tiene activado el *device flow*.
    #[error("GitHub rejected the application")]
    Rejected,
    /// La renovación ya no vale: hay que volver a autorizar.
    #[error("the session is no longer valid")]
    Revoked,
    #[error("unexpected response")]
    InvalidResponse,
}

/// Lo que la persona escribe en GitHub y lo que la aplicación guarda mientras tanto, en memoria.
#[derive(Debug)]
pub struct DeviceCode {
    pub device_code: SecretString,
    pub user_code: String,
    pub verification_uri: GitHubUrl,
    pub expires_in: Duration,
    pub interval: Duration,
}

#[derive(Debug)]
pub struct AppTokens {
    pub access: SecretString,
    /// `None`: no caduca.
    pub access_expires_in: Option<Duration>,
    pub refresh: Option<SecretString>,
    pub refresh_expires_in: Option<Duration>,
}

#[derive(Debug)]
pub enum Poll {
    Pending,
    /// Hay que preguntar más despacio; con el nuevo intervalo si GitHub lo da.
    SlowDown(Option<Duration>),
    Granted(AppTokens),
    Denied,
    Expired,
}

/// Las únicas peticiones que no son de lectura, y solo a las dos rutas del flujo en `github.com`.
pub trait DeviceAuthorizer: Send + Sync {
    fn start(&self, client_id: &str) -> impl Future<Output = Result<DeviceCode, AuthError>> + Send;

    fn poll(
        &self,
        client_id: &str,
        device_code: &SecretString,
    ) -> impl Future<Output = Result<Poll, AuthError>> + Send;

    fn refresh(
        &self,
        client_id: &str,
        refresh_token: &SecretString,
    ) -> impl Future<Output = Result<AppTokens, AuthError>> + Send;
}

/// Un cerrojo que vale entre procesos (aplicación y CLI): la renovación anula la anterior.
pub trait SessionLock: Send + Sync {
    type Guard: Send;

    fn lock(&self) -> impl Future<Output = Result<Self::Guard, DataError>> + Send;
}

#[derive(Clone)]
struct Session {
    client_id: String,
    access: SecretString,
    access_expires: Option<Timestamp>,
    refresh: Option<SecretString>,
    refresh_expires: Option<Timestamp>,
    /// GitHub ya no la renueva: no se vuelve a preguntar.
    expired: bool,
}

/// En qué situación está la sesión de la aplicación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    None,
    Active,
    /// Hay que volver a entrar.
    Expired,
}

impl Session {
    fn new(client_id: &str, tokens: AppTokens, now: Timestamp) -> Self {
        let at = |after: Duration| {
            Timestamp(
                now.0
                    .saturating_add(i64::try_from(after.as_secs()).unwrap_or(i64::MAX)),
            )
        };
        Self {
            client_id: client_id.to_owned(),
            access: tokens.access,
            access_expires: tokens.access_expires_in.map(at),
            refresh: tokens.refresh,
            refresh_expires: tokens.refresh_expires_in.map(at),
            expired: false,
        }
    }

    /// Los tokens no tienen saltos de línea: basta una línea por campo.
    fn encode(&self) -> SecretString {
        let time = |at: Option<Timestamp>| at.map_or_else(String::new, |at| at.0.to_string());
        SecretString::from(format!(
            "1\n{}\n{}\n{}\n{}\n{}\n{}",
            self.client_id,
            self.access.expose_secret(),
            time(self.access_expires),
            self.refresh
                .as_ref()
                .map_or("", ExposeSecret::expose_secret),
            time(self.refresh_expires),
            if self.expired { "expired" } else { "" },
        ))
    }

    fn decode(text: &SecretString) -> Option<Self> {
        let mut lines = text.expose_secret().split('\n');
        let time = |line: &str| line.parse().ok().map(Timestamp);
        if lines.next()? != "1" {
            return None;
        }
        Some(Self {
            client_id: lines.next()?.to_owned(),
            access: SecretString::from(lines.next()?),
            access_expires: time(lines.next()?),
            refresh: Some(lines.next()?)
                .filter(|line| !line.is_empty())
                .map(SecretString::from),
            refresh_expires: time(lines.next()?),
            expired: lines.next() == Some("expired"),
        })
    }

    fn fresh(&self, now: Timestamp) -> bool {
        self.access_expires
            .is_none_or(|at| at.since(now) > RENEW_BEFORE)
    }

    /// El token de renovación, si todavía puede servir.
    fn renewal(&self, now: Timestamp) -> Option<&SecretString> {
        self.refresh
            .as_ref()
            .filter(|_| !self.expired && self.refresh_expires.is_none_or(|at| now < at))
    }

    fn state(&self, now: Timestamp) -> SessionState {
        let over = self.access_expires.is_some_and(|at| at <= now);
        if self.expired || (over && self.renewal(now).is_none()) {
            SessionState::Expired
        } else {
            SessionState::Active
        }
    }
}

/// Una sesión renovada que el llavero no dejó guardar: se usa desde memoria y se reintenta.
struct Unsaved {
    /// Lo que había en el llavero. Si cambia, otro ha entrado o salido y esto ya no vale.
    replaced: SecretString,
    session: Session,
}

impl Unsaved {
    /// Si lo escrito es lo que esta sesión sustituye: tal cual, o marcado como caducado por otro proceso que intentó
    /// renovar con el token ya usado.
    fn stands_for(&self, stored: &SecretString) -> bool {
        if stored.expose_secret() == self.replaced.expose_secret() {
            return true;
        }
        let refresh = |text| {
            Session::decode(text)
                .map(|session| (session.expired, session.refresh.unwrap_or_default()))
        };
        match (refresh(stored), refresh(&self.replaced)) {
            (Some((true, now)), Some((_, before))) => {
                !now.expose_secret().is_empty() && now.expose_secret() == before.expose_secret()
            }
            _ => false,
        }
    }
}

struct Inner<S, A, K, L> {
    store: S,
    authorizer: A,
    clock: K,
    lock: L,
    unsaved: Mutex<Option<Unsaved>>,
    /// Ocupado mientras hay una renovación en marcha, aunque nadie la espere ya.
    busy: Arc<RwLock<()>>,
}

/// El llavero, resolviendo las cuentas conectadas con la aplicación.
pub struct AppSecrets<S, A, K, L> {
    inner: Arc<Inner<S, A, K, L>>,
}

impl<S, A, K, L> Inner<S, A, K, L>
where
    S: SecretStore + 'static,
    A: DeviceAuthorizer + 'static,
    K: Clock + 'static,
    L: SessionLock + 'static,
{
    fn unsaved(&self) -> MutexGuard<'_, Option<Unsaved>> {
        self.unsaved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// La sesión vigente: la del llavero o, si no se pudo guardar la renovada, esa.
    async fn session(&self, ctx: &Context) -> Result<Option<Session>, SecretError> {
        Ok(self.stored(ctx).await?.map(|(_, session)| session))
    }

    /// Lo que hay escrito en el llavero y la sesión vigente.
    async fn stored(&self, ctx: &Context) -> Result<Option<(SecretString, Session)>, SecretError> {
        let stored = self.store.token(ctx, SESSION).await?;
        let mut unsaved = self.unsaved();
        let Some(text) = stored else {
            *unsaved = None;
            return Ok(None);
        };
        if let Some(pending) = unsaved.as_mut() {
            if pending.stands_for(&text) {
                pending.replaced = text.clone();
                return Ok(Some((text, pending.session.clone())));
            }
            *unsaved = None;
        }
        drop(unsaved);
        Ok(Session::decode(&text).map(|session| (text, session)))
    }

    /// Guarda en el llavero en lugar de `replaced`, que se leyó con el cerrojo cogido; si no deja, la recuerda hasta
    /// poder. No se vuelve a leer: un llavero cerrado del todo tampoco dejaría, y la renovada se perdería. Devuelve lo
    /// que queda escrito.
    async fn keep(&self, ctx: &Context, replaced: SecretString, session: Session) -> SecretString {
        let text = session.encode();
        if self.store.set_token(ctx, SESSION, &text).await.is_ok() {
            *self.unsaved() = None;
            return text;
        }
        *self.unsaved() = Some(Unsaved {
            replaced: replaced.clone(),
            session,
        });
        replaced
    }

    /// Renueva y guarda, con el cerrojo. Sin red no se pierde la sesión: se entrega el acceso que había y la petición
    /// que venga fallará como cualquier otra sin red.
    async fn renew(&self, ctx: &Context) -> Result<Option<SecretString>, SecretError> {
        let _guard = self
            .lock
            .lock()
            .await
            .map_err(|_| SecretError::Unavailable)?;
        // Otro puede haberla renovado o cerrado mientras se esperaba.
        let Some((mut stored, session)) = self.stored(ctx).await? else {
            return Ok(None);
        };
        let pending = self.unsaved().is_some();
        if pending {
            stored = self.keep(ctx, stored, session.clone()).await;
        }
        let now = self.clock.now();
        let Some(refresh) = session.renewal(now).filter(|_| !session.fresh(now)) else {
            return Ok(Some(session.access));
        };
        match self.authorizer.refresh(&session.client_id, refresh).await {
            Ok(tokens) => {
                let renewed = Session::new(&session.client_id, tokens, now);
                let access = renewed.access.clone();
                self.keep(ctx, stored, renewed).await;
                Ok(Some(access))
            }
            // Ya no vale: se marca para no insistir.
            Err(AuthError::Revoked | AuthError::Rejected) => {
                let access = session.access.clone();
                self.keep(
                    ctx,
                    stored,
                    Session {
                        expired: true,
                        ..session
                    },
                )
                .await;
                Ok(Some(access))
            }
            Err(AuthError::Network | AuthError::InvalidResponse) => Ok(Some(session.access)),
        }
    }
}

impl<S, A, K, L> AppSecrets<S, A, K, L>
where
    S: SecretStore + 'static,
    A: DeviceAuthorizer + 'static,
    K: Clock + 'static,
    L: SessionLock + 'static,
{
    pub fn new(store: S, authorizer: A, clock: K, lock: L) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                authorizer,
                clock,
                lock,
                unsaved: Mutex::default(),
                busy: Arc::default(),
            }),
        }
    }

    /// Un acceso vigente, renovándolo si hace falta.
    async fn access(&self, ctx: &Context) -> Result<Option<SecretString>, SecretError> {
        let Some(session) = self.inner.session(ctx).await? else {
            return Ok(None);
        };
        let now = self.inner.clock.now();
        let pending = self.inner.unsaved().is_some();
        let due = !session.fresh(now) && session.renewal(now).is_some();
        if !due && !pending {
            return Ok(Some(session.access));
        }
        let working = Arc::clone(&self.inner.busy).read_owned().await;
        let inner = Arc::clone(&self.inner);
        let ctx = ctx.clone();
        // En su propia tarea: dejar de esperar no abandona un «renovar y guardar» a medias.
        let renewal = tokio::spawn(async move {
            let _working = working;
            inner.renew(&ctx).await
        });
        renewal.await.map_err(|_| SecretError::Unavailable)?
    }
}

impl<S, A, K, L> SecretStore for AppSecrets<S, A, K, L>
where
    S: SecretStore + 'static,
    A: DeviceAuthorizer + 'static,
    K: Clock + 'static,
    L: SessionLock + 'static,
{
    async fn token(&self, ctx: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        if owner == ACCESS {
            return self.access(ctx).await;
        }
        if owner == SESSION {
            let session = self.inner.session(ctx).await?;
            return Ok(session.map(|session| session.encode()));
        }
        match self.inner.store.token(ctx, owner).await? {
            Some(found) if found.expose_secret() == MARKER => self.access(ctx).await,
            other => Ok(other),
        }
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        if owner == SESSION {
            *self.inner.unsaved() = None;
        }
        self.inner.store.set_token(ctx, owner, token).await
    }

    async fn delete_token(&self, ctx: &Context, owner: &str) -> Result<(), SecretError> {
        if owner == SESSION {
            *self.inner.unsaved() = None;
        }
        self.inner.store.delete_token(ctx, owner).await
    }

    /// Las renovaciones en marcha: GitHub ya habrá anulado el token anterior.
    async fn settle(&self, limit: Duration) {
        let _idle = tokio::time::timeout(limit, self.inner.busy.write()).await;
    }
}

/// Al conectar una cuenta con la aplicación, en su entrada va la marca y no el acceso.
struct Marked<'a, S>(&'a S);

impl<S: SecretStore> SecretStore for Marked<'_, S> {
    fn token(
        &self,
        ctx: &Context,
        owner: &str,
    ) -> impl Future<Output = Result<Option<SecretString>, SecretError>> + Send {
        self.0.token(ctx, owner)
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        _token: &SecretString,
    ) -> Result<(), SecretError> {
        self.0
            .set_token(ctx, owner, &SecretString::from(MARKER))
            .await
    }

    fn delete_token(
        &self,
        ctx: &Context,
        owner: &str,
    ) -> impl Future<Output = Result<(), SecretError>> + Send {
        self.0.delete_token(ctx, owner)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LoginError {
    #[error(transparent)]
    App(#[from] AppError),
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error("the code expired")]
    Expired,
    #[error("the authorization was denied")]
    Denied,
    #[error("cancelled")]
    Cancelled,
}

/// Una instalación y los repositorios a los que da acceso, sin los excluidos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallationAccess {
    pub installation: AppInstallation,
    pub repos: Vec<String>,
}

/// Iniciar y cerrar la sesión y conectar propietarios con ella.
pub struct GitHubApp<'a, G, S, D, C, A, K, L> {
    pub identity: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub authorizer: &'a A,
    pub clock: &'a K,
    /// El mismo cerrojo que la renovación: entrar y salir no se cruzan con ella.
    pub lock: &'a L,
}

impl<G, S, D, C, A, K, L> GitHubApp<'_, G, S, D, C, A, K, L>
where
    G: IdentityProvider,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    A: DeviceAuthorizer,
    K: Clock,
    L: SessionLock,
{
    /// # Errors
    ///
    /// Si falla el llavero.
    pub async fn session(&self, ctx: &Context) -> Result<SessionState, AppError> {
        let stored = self.secrets.token(ctx, SESSION).await?;
        let session = stored.as_ref().and_then(Session::decode);
        Ok(session.map_or(SessionState::None, |session| {
            session.state(self.clock.now())
        }))
    }

    /// El acceso vigente de la sesión.
    ///
    /// # Errors
    ///
    /// [`AppError::MissingToken`] sin sesión.
    pub async fn access(&self, ctx: &Context) -> Result<SecretString, AppError> {
        self.secrets
            .token(ctx, ACCESS)
            .await?
            .ok_or(AppError::MissingToken)
    }

    /// Pregunta a GitHub, respetando el intervalo y los avisos de ir más despacio, hasta que la persona autorice,
    /// caduque el código o `cancel` se resuelva. Al autorizar, guarda la sesión.
    ///
    /// # Errors
    ///
    /// Si se cancela, caduca, se deniega, GitHub rechaza la aplicación o falla el llavero.
    pub async fn wait(
        &self,
        ctx: &Context,
        client_id: &str,
        code: &DeviceCode,
        cancel: impl Future<Output = ()> + Send,
    ) -> Result<(), LoginError> {
        let mut cancel = std::pin::pin!(cancel);
        let mut interval = code.interval.max(MIN_INTERVAL);
        let mut waited = Duration::ZERO;
        loop {
            tokio::select! {
                biased;
                () = &mut cancel => return Err(LoginError::Cancelled),
                () = tokio::time::sleep(interval) => {}
            }
            waited += interval;
            if waited >= code.expires_in {
                return Err(LoginError::Expired);
            }
            let answer = tokio::select! {
                biased;
                () = &mut cancel => return Err(LoginError::Cancelled),
                answer = self.authorizer.poll(client_id, &code.device_code) => answer,
            };
            match answer {
                // Sin red se sigue intentando mientras el código valga.
                Ok(Poll::Pending) | Err(AuthError::Network) => {}
                Ok(Poll::SlowDown(next)) => {
                    interval = next.unwrap_or(interval + MIN_INTERVAL).max(interval);
                }
                Ok(Poll::Granted(tokens)) => {
                    let session = Session::new(client_id, tokens, self.clock.now());
                    let _guard = self.lock.lock().await.map_err(AppError::from)?;
                    // Cancelado mientras se esperaba la respuesta o el cerrojo: no se guarda.
                    tokio::select! {
                        biased;
                        () = &mut cancel => return Err(LoginError::Cancelled),
                        () = std::future::ready(()) => {}
                    }
                    return self
                        .secrets
                        .set_token(ctx, SESSION, &session.encode())
                        .await
                        .map_err(|error| AppError::from(error).into());
                }
                Ok(Poll::Denied) => return Err(LoginError::Denied),
                Ok(Poll::Expired) => return Err(LoginError::Expired),
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Borra la sesión de este equipo. Las cuentas conectadas con ella dejan de actualizarse hasta volver a entrar.
    ///
    /// # Errors
    ///
    /// Si falla el llavero.
    pub async fn sign_out(&self, ctx: &Context) -> Result<(), AppError> {
        let _guard = self.lock.lock().await?;
        Ok(self.secrets.delete_token(ctx, SESSION).await?)
    }

    /// Dónde está instalada la aplicación y qué repositorios abre. De un propietario excluido no se pide nada y los
    /// repositorios excluidos no se enseñan.
    ///
    /// # Errors
    ///
    /// Sin sesión, con la configuración rota o si falla GitHub.
    pub async fn installations(&self, ctx: &Context) -> Result<Vec<InstallationAccess>, AppError>
    where
        G: InstallationSource + RepoSource,
    {
        let rules = self.config.label_rules(ctx).await?;
        let token = self.access(ctx).await?;
        let mut found = Vec::new();
        for installation in self.identity.installations(&token).await? {
            if rules.is_owner_excluded(&installation.owner) {
                continue;
            }
            let repos = if installation.suspended {
                Vec::new()
            } else {
                let account = Account {
                    id: AccountId(0),
                    owner: installation.owner.clone(),
                    owner_type: installation.owner_type,
                    expires_at: None,
                    access: AccessState::Granted,
                };
                self.identity
                    .repos(&account, &token)
                    .await?
                    .into_iter()
                    .filter(|repo| !rules.is_excluded(&repo.owner, &repo.name))
                    .map(|repo| repo.name)
                    .collect()
            };
            found.push(InstallationAccess {
                installation,
                repos,
            });
        }
        Ok(found)
    }

    /// Como [`ConnectAccount`], con la sesión en vez de un token.
    ///
    /// # Errors
    ///
    /// Los de [`ConnectAccount`], o que no haya sesión.
    pub async fn connect(&self, ctx: &Context, owner: &str) -> Result<ConnectedAccount, AppError> {
        let token = self.access(ctx).await?;
        ConnectAccount {
            identity: self.identity,
            secrets: &Marked(self.secrets),
            data: self.data,
            config: self.config,
        }
        .execute(ctx, owner, token)
        .await
    }
}
