//! Pruebas sin D-Bus: un almacén en memoria sobre la API de `keyring-core`.

use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use keyring_core::api::{Credential, CredentialApi, CredentialStoreApi};
use keyring_core::{Entry, Error, Result};
use pluton_application::ports::{SecretError, SecretStore};
use pluton_application::{Context, ProfileId, SecretString, UserId};
use secrecy::ExposeSecret;

use super::{
    Connect, IS_LOCKED, LockProbe, SERVICE, SecretServiceStore, Session, TIMEOUT, connect_system,
    keyring_error, service_error, user_attribute,
};

const SENTINEL: &str = "ghp_CENTINELA_no_es_un_token_0000";

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone)]
struct Item {
    id: usize,
    service: String,
    user: String,
    secret: Vec<u8>,
}

#[derive(Debug, Default)]
struct Keyring {
    items: Mutex<Vec<Item>>,
    next_id: AtomicUsize,
    builds: AtomicUsize,
    probes: AtomicUsize,
    connects: AtomicUsize,
    locked: AtomicBool,
}

impl Keyring {
    fn add(&self, service: &str, user: &str, secret: &[u8]) {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        guard(&self.items).push(Item {
            id,
            service: service.to_owned(),
            user: user.to_owned(),
            secret: secret.to_vec(),
        });
    }

    fn items(&self) -> Vec<Item> {
        guard(&self.items).clone()
    }
}

#[derive(Debug)]
struct FakeStore(Arc<Keyring>);

impl CredentialStoreApi for FakeStore {
    fn vendor(&self) -> String {
        "prueba".to_owned()
    }

    fn id(&self) -> String {
        "prueba".to_owned()
    }

    fn build(
        &self,
        service: &str,
        user: &str,
        modifiers: Option<&HashMap<&str, &str>>,
    ) -> Result<Entry> {
        // Sin modificadores: etiqueta y atributos solo salen del servicio y el usuario.
        assert!(modifiers.is_none());
        self.0.builds.fetch_add(1, Ordering::SeqCst);
        Ok(Entry::new_with_credential(Arc::new(Specifier {
            keyring: Arc::clone(&self.0),
            service: service.to_owned(),
            user: user.to_owned(),
        })))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Debug)]
struct Specifier {
    keyring: Arc<Keyring>,
    service: String,
    user: String,
}

impl Specifier {
    fn unique(&self) -> Result<usize> {
        let ids: Vec<usize> = self
            .keyring
            .items()
            .iter()
            .filter(|item| item.service == self.service && item.user == self.user)
            .map(|item| item.id)
            .collect();
        match ids.as_slice() {
            [] => Err(Error::NoEntry),
            [id] => Ok(*id),
            _ => Err(Error::Ambiguous(
                ids.iter()
                    .map(|&id| {
                        Entry::new_with_credential(Arc::new(Found {
                            keyring: Arc::clone(&self.keyring),
                            id,
                        }))
                    })
                    .collect(),
            )),
        }
    }
}

/// Un elemento concreto, como los que devuelve una búsqueda ambigua.
#[derive(Debug)]
struct Found {
    keyring: Arc<Keyring>,
    id: usize,
}

macro_rules! unused_credential_methods {
    () => {
        fn get_credential(&self) -> Result<Option<Arc<Credential>>> {
            Ok(None)
        }

        fn get_specifiers(&self) -> Option<(String, String)> {
            None
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    };
}

impl CredentialApi for Specifier {
    fn set_secret(&self, secret: &[u8]) -> Result<()> {
        match self.unique() {
            Ok(id) => {
                for item in guard(&self.keyring.items).iter_mut() {
                    if item.id == id {
                        item.secret = secret.to_vec();
                    }
                }
                Ok(())
            }
            Err(Error::NoEntry) => {
                self.keyring.add(&self.service, &self.user, secret);
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn get_secret(&self) -> Result<Vec<u8>> {
        let id = self.unique()?;
        let items = self.keyring.items();
        let item = items.into_iter().find(|item| item.id == id);
        item.map(|item| item.secret).ok_or(Error::NoEntry)
    }

    fn delete_credential(&self) -> Result<()> {
        let id = self.unique()?;
        guard(&self.keyring.items).retain(|item| item.id != id);
        Ok(())
    }

    unused_credential_methods!();
}

impl CredentialApi for Found {
    fn set_secret(&self, _: &[u8]) -> Result<()> {
        Err(Error::NoEntry)
    }

    fn get_secret(&self) -> Result<Vec<u8>> {
        Err(Error::NoEntry)
    }

    fn delete_credential(&self) -> Result<()> {
        guard(&self.keyring.items).retain(|item| item.id != self.id);
        Ok(())
    }

    unused_credential_methods!();
}

struct Probe(Arc<Keyring>);

impl LockProbe for Probe {
    fn is_locked(&self, _: &str, _: &str) -> std::result::Result<bool, SecretError> {
        self.0.probes.fetch_add(1, Ordering::SeqCst);
        Ok(self.0.locked.load(Ordering::SeqCst))
    }
}

fn session(keyring: &Arc<Keyring>) -> Session {
    Session {
        store: Arc::new(FakeStore(Arc::clone(keyring))),
        probe: Box::new(Probe(Arc::clone(keyring))),
    }
}

fn adapter(keyring: &Arc<Keyring>) -> SecretServiceStore {
    let keyring = Arc::clone(keyring);
    let connect: Arc<Connect> = Arc::new(move || {
        keyring.connects.fetch_add(1, Ordering::SeqCst);
        Ok(session(&keyring))
    });
    SecretServiceStore::with(SERVICE, TIMEOUT, connect)
}

fn secret(value: &str) -> SecretString {
    SecretString::from(value)
}

async fn stored(store: &SecretServiceStore, ctx: &Context, owner: &str) -> Option<String> {
    let token = store.token(ctx, owner).await.unwrap();
    token.map(|token| token.expose_secret().to_owned())
}

#[tokio::test]
async fn stores_reads_and_deletes_by_owner_ignoring_case() {
    let keyring = Arc::default();
    let store = adapter(&keyring);
    let ctx = Context::local();

    assert_eq!(stored(&store, &ctx, "Octo-Org").await, None);
    store
        .set_token(&ctx, "Octo-Org", &secret("uno"))
        .await
        .unwrap();
    store
        .set_token(&ctx, "octo-org", &secret("dos"))
        .await
        .unwrap();
    store
        .set_token(&ctx, "otra", &secret("tres"))
        .await
        .unwrap();

    assert_eq!(stored(&store, &ctx, "OCTO-ORG").await.unwrap(), "dos");
    assert_eq!(keyring.items().len(), 2);
    store.delete_token(&ctx, "Octo-org").await.unwrap();
    assert_eq!(stored(&store, &ctx, "octo-org").await, None);
    assert_eq!(stored(&store, &ctx, "otra").await.unwrap(), "tres");
    // Una sola conexión para todo.
    assert_eq!(keyring.connects.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn keeps_users_and_profiles_apart() {
    let keyring = Arc::default();
    let store = adapter(&keyring);
    let ctx = Context::local();
    let mut other_user = Context::local();
    other_user.user = UserId("otra-persona".to_owned());
    let mut other_profile = Context::local();
    other_profile.profile = ProfileId("trabajo".to_owned());

    store.set_token(&ctx, "octo", &secret("uno")).await.unwrap();

    assert_eq!(stored(&store, &other_user, "octo").await, None);
    assert_eq!(stored(&store, &other_profile, "octo").await, None);
    store.delete_token(&other_profile, "octo").await.unwrap();
    assert_eq!(stored(&store, &ctx, "octo").await.unwrap(), "uno");
}

#[test]
fn the_user_attribute_cannot_be_confused() {
    let context = |user: &str, profile: &str| {
        let mut ctx = Context::local();
        ctx.user = UserId(user.to_owned());
        ctx.profile = ProfileId(profile.to_owned());
        ctx
    };
    assert_ne!(
        user_attribute(&context("a/b", "c"), "d"),
        user_attribute(&context("a", "b/c"), "d")
    );
    assert_ne!(
        user_attribute(&context("a%2Fb", "c"), "d"),
        user_attribute(&context("a/b", "c"), "d")
    );
    assert_eq!(
        user_attribute(&Context::local(), "Octo"),
        "local/default/octo"
    );
}

#[tokio::test]
async fn deleting_what_does_not_exist_is_not_an_error() {
    let store = adapter(&Arc::default());
    let deleted = store.delete_token(&Context::local(), "nadie").await;
    assert_eq!(deleted, Ok(()));
}

#[tokio::test]
async fn a_locked_keyring_is_reported_without_touching_the_store_or_retrying() {
    let keyring = Arc::<Keyring>::default();
    keyring.locked.store(true, Ordering::SeqCst);
    let store = adapter(&keyring);
    let ctx = Context::local();

    let read = store.token(&ctx, "octo").await.map(|_| ());
    let written = store.set_token(&ctx, "octo", &secret(SENTINEL)).await;
    let deleted = store.delete_token(&ctx, "octo").await;

    assert_eq!(read, Err(SecretError::Locked));
    assert_eq!(written, Err(SecretError::Locked));
    assert_eq!(deleted, Err(SecretError::Locked));
    assert_eq!(keyring.builds.load(Ordering::SeqCst), 0);
    assert_eq!(keyring.probes.load(Ordering::SeqCst), 3);

    keyring.locked.store(false, Ordering::SeqCst);
    assert_eq!(stored(&store, &ctx, "octo").await, None);
}

#[tokio::test]
async fn connects_lazily_and_again_after_a_failure() {
    let keyring = Arc::<Keyring>::default();
    let counter = Arc::clone(&keyring);
    let connect: Arc<Connect> = Arc::new(move || {
        if counter.connects.fetch_add(1, Ordering::SeqCst) == 0 {
            Err(SecretError::Unavailable)
        } else {
            Ok(session(&counter))
        }
    });
    let store = SecretServiceStore::with(SERVICE, TIMEOUT, connect);
    let ctx = Context::local();
    assert_eq!(keyring.connects.load(Ordering::SeqCst), 0);

    let first = store.delete_token(&ctx, "octo").await;

    assert_eq!(first, Err(SecretError::Unavailable));
    assert_eq!(keyring.connects.load(Ordering::SeqCst), 1);
    assert_eq!(store.delete_token(&ctx, "octo").await, Ok(()));
    assert_eq!(keyring.connects.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_hung_keyring_times_out_without_piling_up_calls() {
    let keyring = Arc::<Keyring>::default();
    let counter = Arc::clone(&keyring);
    let (release, blocked) = mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let connect: Arc<Connect> = Arc::new(move || {
        counter.connects.fetch_add(1, Ordering::SeqCst);
        // Se desbloquea al soltar el emisor.
        while guard(&blocked).recv().is_ok() {}
        Ok(session(&counter))
    });
    let mut store = SecretServiceStore::with(SERVICE, Duration::from_millis(100), connect);
    let ctx = Context::local();

    let first = store.delete_token(&ctx, "octo").await;
    let second = store.delete_token(&ctx, "octo").await;

    assert_eq!(first, Err(SecretError::Unavailable));
    assert_eq!(second, Err(SecretError::Unavailable));
    assert_eq!(keyring.connects.load(Ordering::SeqCst), 1);
    drop(release);
    store.timeout = TIMEOUT;
    assert_eq!(store.delete_token(&ctx, "octo").await, Ok(()));
}

#[tokio::test]
async fn duplicated_items_are_never_guessed_and_get_cleaned() {
    let keyring = Arc::<Keyring>::default();
    let ctx = Context::local();
    let user = user_attribute(&ctx, "octo");
    keyring.add(SERVICE, &user, b"viejo");
    keyring.add(SERVICE, &user, b"otro");
    let store = adapter(&keyring);

    assert_eq!(stored(&store, &ctx, "octo").await, None);
    store
        .set_token(&ctx, "octo", &secret("nuevo"))
        .await
        .unwrap();
    assert_eq!(keyring.items().len(), 1);
    assert_eq!(stored(&store, &ctx, "octo").await.unwrap(), "nuevo");

    keyring.add(SERVICE, &user, b"otro");
    store.delete_token(&ctx, "octo").await.unwrap();
    assert!(keyring.items().is_empty());
}

#[tokio::test]
async fn an_unreadable_item_counts_as_no_token() {
    let keyring = Arc::<Keyring>::default();
    let ctx = Context::local();
    keyring.add(SERVICE, &user_attribute(&ctx, "octo"), &[0xff, 0xfe]);

    assert_eq!(stored(&adapter(&keyring), &ctx, "octo").await, None);
}

#[tokio::test]
async fn the_token_only_lives_in_the_secret() {
    let keyring = Arc::<Keyring>::default();
    let store = adapter(&keyring);
    let ctx = Context::local();

    store
        .set_token(&ctx, "octo", &secret(SENTINEL))
        .await
        .unwrap();
    let token = store.token(&ctx, "octo").await.unwrap().unwrap();

    assert_eq!(token.expose_secret(), SENTINEL);
    assert!(!format!("{token:?}").contains(SENTINEL));
    let item = &keyring.items()[0];
    assert!(!item.service.contains(SENTINEL));
    assert!(!item.user.contains(SENTINEL));

    // Ni un error de la crate que arrastre el secreto llega a quien llama.
    for error in [
        Error::BadEncoding(SENTINEL.into()),
        Error::PlatformFailure(SENTINEL.into()),
        Error::NoStorageAccess(SENTINEL.into()),
    ] {
        let mapped = keyring_error(&error);
        assert!(!format!("{mapped} {mapped:?}").contains("CENTINELA"));
    }
}

#[test]
fn maps_the_errors_of_the_crates() {
    use secret_service::Error as Service;
    let locked = |cause: Service| keyring_error(&Error::NoStorageAccess(Box::new(cause)));

    assert_eq!(locked(Service::Locked), SecretError::Locked);
    assert_eq!(locked(Service::Prompt), SecretError::Locked);
    assert_eq!(locked(Service::NoResult), SecretError::Unavailable);
    assert_eq!(
        keyring_error(&Error::PlatformFailure(IS_LOCKED.into())),
        SecretError::Locked
    );
    assert_eq!(
        keyring_error(&Error::PlatformFailure("sin bus".into())),
        SecretError::Unavailable
    );
    assert_eq!(service_error(&Service::Locked), SecretError::Locked);
    assert_eq!(service_error(&Service::Prompt), SecretError::Locked);
    assert_eq!(
        service_error(&Service::Unavailable),
        SecretError::Unavailable
    );
}

/// Ida y vuelta con el llavero real y secretos falsos, en un servicio aparte que siempre se limpia.
///
/// `cargo test -p pluton-adapters --locked -- --ignored real_keyring`
#[tokio::test]
#[ignore = "usa el llavero real de la sesión"]
async fn real_keyring_round_trip() {
    let store =
        SecretServiceStore::with("pluton-control-pruebas", TIMEOUT, Arc::new(connect_system));
    let ctx = Context::local();
    let owner = "propietario-ficticio";

    // Sin `unwrap` ni `assert` hasta haber borrado.
    let first = store.set_token(&ctx, owner, &secret("falso-1")).await;
    let second = store.set_token(&ctx, owner, &secret(SENTINEL)).await;
    let read = store.token(&ctx, owner).await;
    let deleted = store.delete_token(&ctx, owner).await;
    let after = store.token(&ctx, owner).await;
    let deleted_again = store.delete_token(&ctx, owner).await;

    assert_eq!(first, Ok(()));
    assert_eq!(second, Ok(()));
    let read = read.map(|token| token.map(|token| token.expose_secret().to_owned()));
    assert_eq!(read, Ok(Some(SENTINEL.to_owned())));
    assert_eq!(deleted, Ok(()));
    assert!(matches!(after, Ok(None)));
    assert_eq!(deleted_again, Ok(()));
}
