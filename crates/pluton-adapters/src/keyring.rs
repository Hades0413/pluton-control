//! Llavero del sistema sobre el Secret Service (solo Linux).
//!
//! Con el llavero bloqueado, `zbus-secret-service-keyring-store` 2.0.0 abre el diálogo de desbloqueo al buscar un
//! elemento (`unlock_all`) y al crear uno (`Collection::unlock`), y no se puede configurar. Por eso, antes de cada
//! llamada a la crate se consulta el bloqueo con `secret-service`, que no abre ningún diálogo, y se devuelve
//! [`SecretError::Locked`]. Si el llavero se bloquea justo entre la consulta y la llamada puede aparecer un diálogo,
//! uno solo: nada se reintenta y las operaciones van de una en una.
//!
//! El token no va en el nombre, los atributos ni la etiqueta del elemento, y ningún error de las crates sale de aquí.

use std::sync::Arc;
use std::time::Duration;

use keyring_core::{CredentialStore, Entry, Error};
use pluton_application::Context;
use pluton_application::ports::{SecretError, SecretStore};
use secrecy::{ExposeSecret, SecretString};
use secret_service::EncryptionType;
use secret_service::blocking::SecretService;
use tokio::sync::Mutex;
use zbus_secret_service_keyring_store::Store;

/// Atributo `service` de los elementos.
const SERVICE: &str = "pluton-control";
/// Espera máxima de cada operación, incluido el turno.
const TIMEOUT: Duration = Duration::from_secs(10);
/// Nombre del error D-Bus de un objeto bloqueado.
const IS_LOCKED: &str = "org.freedesktop.Secret.Error.IsLocked";

/// Consulta de bloqueo que nunca pide desbloquear.
trait LockProbe: Send {
    fn is_locked(&self, service: &str, user: &str) -> Result<bool, SecretError>;
}

/// Conexión abierta con el llavero.
struct Session {
    store: Arc<CredentialStore>,
    probe: Box<dyn LockProbe>,
}

impl Session {
    fn entry(&self, service: &str, user: &str) -> Result<Entry, SecretError> {
        if self.probe.is_locked(service, user)? {
            return Err(SecretError::Locked);
        }
        self.store
            .build(service, user, None)
            .map_err(|error| keyring_error(&error))
    }
}

type Connect = dyn Fn() -> Result<Session, SecretError> + Send + Sync;

/// [`SecretStore`] sobre el Secret Service.
///
/// Crearlo no toca D-Bus: conecta en la primera operación y vuelve a conectar en la siguiente a un fallo. Las
/// operaciones se ejecutan de una en una en el grupo de hilos bloqueantes de Tokio; el `runtime` debe tener el reloj
/// activado.
///
/// Si vence el tiempo se devuelve [`SecretError::Unavailable`], pero la llamada ya iniciada no se puede cancelar y
/// puede completarse después.
pub struct SecretServiceStore {
    service: &'static str,
    timeout: Duration,
    connect: Arc<Connect>,
    session: Arc<Mutex<Option<Session>>>,
}

impl SecretServiceStore {
    #[must_use]
    pub fn new() -> Self {
        Self::with(SERVICE, TIMEOUT, Arc::new(connect_system))
    }

    fn with(service: &'static str, timeout: Duration, connect: Arc<Connect>) -> Self {
        Self {
            service,
            timeout,
            connect,
            session: Arc::default(),
        }
    }

    async fn run<T: Send + 'static>(
        &self,
        ctx: &Context,
        owner: &str,
        operation: impl FnOnce(&Entry) -> Result<T, SecretError> + Send + 'static,
    ) -> Result<T, SecretError> {
        let user = user_attribute(ctx, owner);
        let service = self.service;
        let connect = Arc::clone(&self.connect);
        let session = Arc::clone(&self.session);
        let work = async move {
            let mut slot = session.lock_owned().await;
            tokio::task::spawn_blocking(move || {
                // Sale del hueco para que un fallo o un pánico obliguen a reconectar.
                let session = match slot.take() {
                    Some(session) => session,
                    None => connect()?,
                };
                let result = session
                    .entry(service, &user)
                    .and_then(|entry| operation(&entry));
                if !matches!(result, Err(SecretError::Unavailable)) {
                    *slot = Some(session);
                }
                result
            })
            .await
            .unwrap_or(Err(SecretError::Unavailable))
        };
        tokio::time::timeout(self.timeout, work)
            .await
            .unwrap_or(Err(SecretError::Unavailable))
    }
}

impl Default for SecretServiceStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for SecretServiceStore {
    /// Un elemento repetido o ilegible cuenta como si no hubiera token: no se elige ninguno al azar y volver a
    /// conectar la cuenta lo arregla.
    async fn token(&self, ctx: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        self.run(ctx, owner, read).await
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        let token = token.clone();
        self.run(ctx, owner, move |entry| write(entry, &token))
            .await
    }

    async fn delete_token(&self, ctx: &Context, owner: &str) -> Result<(), SecretError> {
        self.run(ctx, owner, delete).await
    }
}

/// Atributo `username`: usuario, perfil y propietario (GitHub no distingue mayúsculas), sin ambigüedad posible.
fn user_attribute(ctx: &Context, owner: &str) -> String {
    let escape = |part: &str| part.replace('%', "%25").replace('/', "%2F");
    format!(
        "{}/{}/{}",
        escape(&ctx.user.0),
        escape(&ctx.profile.0),
        escape(&owner.to_ascii_lowercase())
    )
}

fn read(entry: &Entry) -> Result<Option<SecretString>, SecretError> {
    match entry.get_secret() {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok().map(SecretString::from)),
        Err(Error::NoEntry | Error::Ambiguous(_)) => Ok(None),
        Err(error) => Err(keyring_error(&error)),
    }
}

/// Con elementos repetidos, los borra todos y deja uno.
fn write(entry: &Entry, token: &SecretString) -> Result<(), SecretError> {
    match entry.set_password(token.expose_secret()) {
        Err(Error::Ambiguous(copies)) => {
            delete_all(&copies)?;
            entry
                .set_password(token.expose_secret())
                .map_err(|error| keyring_error(&error))
        }
        result => result.map_err(|error| keyring_error(&error)),
    }
}

fn delete(entry: &Entry) -> Result<(), SecretError> {
    match entry.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(Error::Ambiguous(copies)) => delete_all(&copies),
        Err(error) => Err(keyring_error(&error)),
    }
}

fn delete_all(copies: &[Entry]) -> Result<(), SecretError> {
    for copy in copies {
        match copy.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => {}
            Err(error) => return Err(keyring_error(&error)),
        }
    }
    Ok(())
}

fn keyring_error(error: &Error) -> SecretError {
    match error {
        // La crate agrupa aquí «bloqueado», «diálogo cancelado» y «no hay resultado».
        Error::NoStorageAccess(cause) => match cause.downcast_ref() {
            Some(secret_service::Error::NoResult) => SecretError::Unavailable,
            _ => SecretError::Locked,
        },
        Error::PlatformFailure(cause) if cause.to_string().contains(IS_LOCKED) => {
            SecretError::Locked
        }
        _ => SecretError::Unavailable,
    }
}

fn service_error(error: &secret_service::Error) -> SecretError {
    match error {
        secret_service::Error::Locked | secret_service::Error::Prompt => SecretError::Locked,
        other if other.to_string().contains(IS_LOCKED) => SecretError::Locked,
        _ => SecretError::Unavailable,
    }
}

struct ServiceProbe(SecretService<'static>);

impl LockProbe for ServiceProbe {
    /// La colección por defecto es donde se escribe; la búsqueda abarca todas las colecciones.
    fn is_locked(&self, service: &str, user: &str) -> Result<bool, SecretError> {
        let default = self
            .0
            .get_default_collection()
            .and_then(|collection| collection.is_locked())
            .map_err(|error| service_error(&error))?;
        if default {
            return Ok(true);
        }
        let found = self
            .0
            .search_items([("service", service), ("username", user)].into())
            .map_err(|error| service_error(&error))?;
        Ok(!found.locked.is_empty())
    }
}

fn connect_system() -> Result<Session, SecretError> {
    let probe =
        SecretService::connect(EncryptionType::Dh).map_err(|error| service_error(&error))?;
    let store = Store::new().map_err(|error| keyring_error(&error))?;
    Ok(Session {
        store,
        probe: Box::new(ServiceProbe(probe)),
    })
}

#[cfg(test)]
mod tests;
