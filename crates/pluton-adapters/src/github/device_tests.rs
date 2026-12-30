#![expect(
    clippy::unused_async_trait_impl,
    reason = "los puertos son asíncronos y los falsos responden al instante"
)]

use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pluton_application::ports::{
    Clock, IdentityProvider, InstallationSource, RepoSource, SecretError, SecretStore,
};
use pluton_application::{
    AppSecrets, AppTokens, AuthError, Context, DeviceAuthorizer, DeviceCode, GitHubApp, LoginError,
    MARKER, Poll, SessionState,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::id::AccountId;
use pluton_domain::link::GitHubUrl;
use pluton_domain::time::Timestamp;
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use tokio::sync::Notify;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{BASE, CODE_PATH, DeviceFlow, TOKEN_PATH};
use crate::github::{Config, GitHubClient};
use crate::{LocalConfig, LocalState, SqliteRepository};

/// Se construyen: el repositorio no lleva cadenas con forma de token.
fn access(name: &str) -> String {
    format!("ghu_{name}")
}

#[derive(Default, Clone)]
struct Keyring(Arc<Mutex<HashMap<String, String>>>);

impl Keyring {
    fn get(&self, owner: &str) -> Option<String> {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.get(owner).cloned()
    }

    fn put(&self, owner: &str, value: &str) {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.insert(owner.to_owned(), value.to_owned());
    }
}

impl SecretStore for Keyring {
    async fn token(&self, _: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        Ok(self.get(owner).map(SecretString::from))
    }

    async fn set_token(
        &self,
        _: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        self.put(owner, token.expose_secret());
        Ok(())
    }

    async fn delete_token(&self, _: &Context, owner: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(owner);
        Ok(())
    }
}

struct At(i64);

impl Clock for At {
    fn now(&self) -> Timestamp {
        Timestamp(self.0)
    }
}

fn folder() -> std::path::PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "pluton-device-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

async fn answering(route: &str, status: u16, body: serde_json::Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(route))
        .respond_with(
            ResponseTemplate::new(status)
                .set_body_json(body)
                .set_delay(Duration::from_millis(20)),
        )
        .mount(&server)
        .await;
    server
}

async fn bodies(server: &MockServer) -> Vec<String> {
    let requests = server.received_requests().await.unwrap();
    requests
        .into_iter()
        .map(|request| String::from_utf8(request.body).unwrap())
        .collect()
}

#[tokio::test]
async fn asks_for_a_code_and_polls_only_github_with_the_public_id() {
    assert_eq!(BASE, "https://github.com");
    let server = answering(
        CODE_PATH,
        200,
        json!({ "device_code": "device-1", "user_code": "ABCD-1234",
                "verification_uri": "https://github.com/login/device", "expires_in": 900, "interval": 5 }),
    )
    .await;

    let code = DeviceFlow::at(server.uri())
        .start("Iv1.example")
        .await
        .unwrap();

    assert_eq!(code.user_code, "ABCD-1234");
    assert_eq!(bodies(&server).await, ["client_id=Iv1.example"]);
    // Una dirección que no es de GitHub no se enseña como enlace.
    let server = answering(
        CODE_PATH,
        200,
        json!({ "device_code": "d", "user_code": "A", "verification_uri": "https://example.test",
                "expires_in": 900 }),
    )
    .await;
    let refused = DeviceFlow::at(server.uri()).start("Iv1.example").await;
    assert_eq!(refused.unwrap_err(), AuthError::InvalidResponse);
}

#[tokio::test]
async fn reads_every_answer_of_the_flow() {
    let device: SecretString = "device-1".into();
    for (error, expected) in [
        ("authorization_pending", "Pending"),
        ("slow_down", "SlowDown(Some(10s))"),
        ("expired_token", "Expired"),
        ("access_denied", "Denied"),
    ] {
        let server = answering(TOKEN_PATH, 200, json!({ "error": error, "interval": 10 })).await;
        let poll = DeviceFlow::at(server.uri())
            .poll("Iv1.example", &device)
            .await
            .unwrap();
        assert_eq!(format!("{poll:?}"), expected);
        let sent = bodies(&server).await;
        assert!(
            sent[0].contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code")
        );
        assert!(!sent[0].contains("secret"), "{sent:?}");
    }
    for (error, expected) in [
        ("incorrect_client_credentials", AuthError::Rejected),
        ("device_flow_disabled", AuthError::Rejected),
        ("bad_refresh_token", AuthError::Revoked),
    ] {
        let server = answering(TOKEN_PATH, 200, json!({ "error": error })).await;
        let refused = DeviceFlow::at(server.uri())
            .refresh("Iv1.example", &"refresh-1".into())
            .await;
        assert_eq!(refused.unwrap_err(), expected);
    }
}

/// Una sesión cuyo acceso caducó en el instante 100.
fn expired_session(keyring: &Keyring) {
    let session = format!("1\nIv1.example\n{}\n100\nrefresh-1\n1000000", access("old"));
    keyring.put("@github-app", &session);
    keyring.put("example-user", MARKER);
}

fn secrets(
    keyring: &Keyring,
    server: &MockServer,
    dir: &std::path::Path,
) -> AppSecrets<Keyring, DeviceFlow, At, LocalState> {
    AppSecrets::new(
        keyring.clone(),
        DeviceFlow::at(server.uri()),
        At(500),
        LocalState::new(Some(dir.to_owned())),
    )
}

#[tokio::test]
async fn two_processes_renew_the_session_only_once() {
    let server = answering(
        TOKEN_PATH,
        200,
        json!({ "access_token": access("new"), "expires_in": 28800, "refresh_token": "refresh-2",
                "refresh_token_expires_in": 15_897_600 }),
    )
    .await;
    let keyring = Keyring::default();
    expired_session(&keyring);
    let dir = folder();
    let (app, cli) = (
        secrets(&keyring, &server, &dir),
        secrets(&keyring, &server, &dir),
    );
    let ctx = Context::local();

    let (first, second) = tokio::join!(
        app.token(&ctx, "example-user"),
        cli.token(&ctx, "example-user")
    );

    for token in [first, second] {
        assert_eq!(token.unwrap().unwrap().expose_secret(), access("new"));
    }
    assert_eq!(bodies(&server).await.len(), 1);
    assert!(keyring.get("@github-app").unwrap().contains("refresh-2"));
    // La entrada de la cuenta sigue siendo solo la marca.
    assert_eq!(keyring.get("example-user").unwrap(), MARKER);
    fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn without_network_the_session_is_kept_and_a_personal_token_is_untouched() {
    let server = answering(TOKEN_PATH, 500, json!({})).await;
    let keyring = Keyring::default();
    expired_session(&keyring);
    keyring.put("other-owner", "fake-personal-token");
    let dir = folder();
    let secrets = secrets(&keyring, &server, &dir);
    let ctx = Context::local();
    let before = keyring.get("@github-app");

    let personal = secrets.token(&ctx, "other-owner").await.unwrap().unwrap();
    assert_eq!(personal.expose_secret(), "fake-personal-token");
    assert_eq!(bodies(&server).await.len(), 0);

    let token = secrets.token(&ctx, "example-user").await.unwrap().unwrap();

    assert_eq!(token.expose_secret(), access("old"));
    assert_eq!(keyring.get("@github-app"), before);
    fs::remove_dir_all(dir).ok();
}

/// Un llavero que no deja escribir mientras está cerrado.
#[derive(Clone)]
struct Locked(Keyring, Arc<AtomicBool>);

impl SecretStore for Locked {
    async fn token(&self, ctx: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        self.0.token(ctx, owner).await
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        if self.1.load(Ordering::Relaxed) {
            return Err(SecretError::Locked);
        }
        self.0.set_token(ctx, owner, token).await
    }

    async fn delete_token(&self, ctx: &Context, owner: &str) -> Result<(), SecretError> {
        self.0.delete_token(ctx, owner).await
    }
}

fn renewed() -> serde_json::Value {
    json!({ "access_token": access("new"), "expires_in": 28800, "refresh_token": "refresh-2",
            "refresh_token_expires_in": 15_897_600 })
}

#[tokio::test]
async fn a_renewed_session_survives_a_keyring_that_refuses_it() {
    let server = answering(TOKEN_PATH, 200, renewed()).await;
    let keyring = Keyring::default();
    expired_session(&keyring);
    let closed = Arc::new(AtomicBool::new(true));
    let secrets = AppSecrets::new(
        Locked(keyring.clone(), Arc::clone(&closed)),
        DeviceFlow::at(server.uri()),
        At(500),
        LocalState::new(Some(folder())),
    );
    let ctx = Context::local();

    for _ in 0..2 {
        let token = secrets.token(&ctx, "example-user").await.unwrap().unwrap();
        assert_eq!(token.expose_secret(), access("new"));
    }
    assert!(keyring.get("@github-app").unwrap().contains("refresh-1"));
    closed.store(false, Ordering::Relaxed);
    secrets.token(&ctx, "example-user").await.unwrap();

    assert!(keyring.get("@github-app").unwrap().contains("refresh-2"));
    assert_eq!(bodies(&server).await.len(), 1);
}

/// Un llavero cerrado del todo: ni leer ni escribir.
#[derive(Clone)]
struct Shut(Keyring, Arc<AtomicBool>);

impl Shut {
    fn check(&self) -> Result<(), SecretError> {
        if self.1.load(Ordering::SeqCst) {
            return Err(SecretError::Locked);
        }
        Ok(())
    }
}

impl SecretStore for Shut {
    async fn token(&self, ctx: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        self.check()?;
        self.0.token(ctx, owner).await
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        self.check()?;
        self.0.set_token(ctx, owner, token).await
    }

    async fn delete_token(&self, ctx: &Context, owner: &str) -> Result<(), SecretError> {
        self.check()?;
        self.0.delete_token(ctx, owner).await
    }
}

/// Como GitHub: cada token de renovación vale una vez. Al contestar cierra el llavero, si se le da.
#[derive(Clone)]
struct OneUse {
    valid: Arc<Mutex<u32>>,
    closes: Arc<AtomicBool>,
}

impl DeviceAuthorizer for OneUse {
    async fn start(&self, _: &str) -> Result<DeviceCode, AuthError> {
        Err(AuthError::Network)
    }

    async fn poll(&self, _: &str, _: &SecretString) -> Result<Poll, AuthError> {
        Err(AuthError::Network)
    }

    async fn refresh(&self, _: &str, refresh: &SecretString) -> Result<AppTokens, AuthError> {
        let next = {
            let mut valid = self.valid.lock().unwrap_or_else(PoisonError::into_inner);
            if refresh.expose_secret() != format!("refresh-{valid}") {
                return Err(AuthError::Revoked);
            }
            *valid += 1;
            *valid
        };
        self.closes.store(true, Ordering::SeqCst);
        Ok(AppTokens {
            access: access("new").into(),
            access_expires_in: Some(Duration::from_hours(8)),
            refresh: Some(format!("refresh-{next}").into()),
            refresh_expires_in: Some(Duration::from_hours(4_000)),
        })
    }
}

#[tokio::test]
async fn a_renewed_session_survives_a_keyring_that_shuts_entirely() {
    let keyring = Keyring::default();
    expired_session(&keyring);
    let shut = Arc::new(AtomicBool::new(false));
    let github = OneUse {
        valid: Arc::new(Mutex::new(1)),
        closes: Arc::clone(&shut),
    };
    let secrets = AppSecrets::new(
        Shut(keyring.clone(), Arc::clone(&shut)),
        github.clone(),
        At(500),
        LocalState::new(Some(folder())),
    );
    let ctx = Context::local();

    let first = secrets.token(&ctx, "example-user").await.unwrap().unwrap();
    shut.store(false, Ordering::SeqCst);
    let second = secrets.token(&ctx, "example-user").await.unwrap().unwrap();

    assert_eq!(first.expose_secret(), access("new"));
    assert_eq!(second.expose_secret(), access("new"));
    assert_eq!(*github.valid.lock().unwrap(), 2);
    let kept = keyring.get("@github-app").unwrap();
    assert!(kept.contains("refresh-2") && !kept.ends_with("expired"));
}

/// Un llavero que deja escribir a ratos: cada escritura gasta una respuesta; al acabarse, siempre deja.
#[derive(Clone)]
struct Fitful(Keyring, Arc<Mutex<Vec<bool>>>);

impl SecretStore for Fitful {
    async fn token(&self, ctx: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        self.0.token(ctx, owner).await
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        let allowed = self.1.lock().unwrap().pop().unwrap_or(true);
        if !allowed {
            return Err(SecretError::Locked);
        }
        self.0.set_token(ctx, owner, token).await
    }

    async fn delete_token(&self, ctx: &Context, owner: &str) -> Result<(), SecretError> {
        self.0.delete_token(ctx, owner).await
    }
}

#[derive(Clone)]
struct Moving(Arc<AtomicI64>);

impl Clock for Moving {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }
}

#[tokio::test]
async fn a_second_renewal_that_cannot_be_saved_replaces_what_is_written_now() {
    let keyring = Keyring::default();
    expired_session(&keyring);
    let github = OneUse {
        valid: Arc::new(Mutex::new(1)),
        closes: Arc::default(),
    };
    let clock = Moving(Arc::new(AtomicI64::new(500)));
    // Se gastan desde el final: no guarda la primera; después guarda esa y no la segunda.
    let writes = Arc::new(Mutex::new(vec![false, true, false]));
    let secrets = AppSecrets::new(
        Fitful(keyring.clone(), writes),
        github.clone(),
        clock.clone(),
        LocalState::new(Some(folder())),
    );
    let ctx = Context::local();

    secrets.token(&ctx, "example-user").await.unwrap();
    clock.0.fetch_add(9 * 3_600, Ordering::SeqCst);
    secrets.token(&ctx, "example-user").await.unwrap();
    assert!(keyring.get("@github-app").unwrap().contains("refresh-2"));
    secrets.token(&ctx, "example-user").await.unwrap();

    assert_eq!(*github.valid.lock().unwrap(), 3);
    let kept = keyring.get("@github-app").unwrap();
    assert!(kept.contains("refresh-3") && !kept.ends_with("expired"));
}

#[tokio::test]
async fn another_process_with_the_used_token_does_not_kill_the_renewed_session() {
    let keyring = Keyring::default();
    expired_session(&keyring);
    let closed = Arc::new(AtomicBool::new(true));
    let github = OneUse {
        valid: Arc::new(Mutex::new(1)),
        closes: Arc::default(),
    };
    let dir = folder();
    let lock = || LocalState::new(Some(dir.clone()));
    let app = AppSecrets::new(
        Locked(keyring.clone(), Arc::clone(&closed)),
        github.clone(),
        At(500),
        lock(),
    );
    let cli = AppSecrets::new(keyring.clone(), github, At(500), lock());
    let ctx = Context::local();

    app.token(&ctx, "example-user").await.unwrap();
    closed.store(false, Ordering::Relaxed);
    cli.token(&ctx, "example-user").await.unwrap();
    assert!(keyring.get("@github-app").unwrap().ends_with("expired"));
    let token = app.token(&ctx, "example-user").await.unwrap().unwrap();

    assert_eq!(token.expose_secret(), access("new"));
    let kept = keyring.get("@github-app").unwrap();
    assert!(kept.contains("refresh-2") && !kept.ends_with("expired"));
}

#[tokio::test]
async fn a_passing_failure_does_not_expire_the_session() {
    for status in [404, 429, 502] {
        let server = answering(TOKEN_PATH, status, json!({})).await;
        let keyring = Keyring::default();
        expired_session(&keyring);
        let before = keyring.get("@github-app");

        secrets(&keyring, &server, &folder())
            .token(&Context::local(), "example-user")
            .await
            .unwrap();

        assert_eq!(keyring.get("@github-app"), before, "{status}");
    }
}

#[tokio::test]
async fn giving_up_waiting_does_not_abandon_the_renewal() {
    let server = answering(TOKEN_PATH, 200, renewed()).await;
    let keyring = Keyring::default();
    expired_session(&keyring);
    let secrets = secrets(&keyring, &server, &folder());
    let ctx = Context::local();

    let impatient = tokio::time::timeout(
        Duration::from_millis(5),
        secrets.token(&ctx, "example-user"),
    )
    .await;
    secrets.settle(Duration::from_secs(5)).await;

    assert!(impatient.is_err());
    assert!(keyring.get("@github-app").unwrap().contains("refresh-2"));
}

#[tokio::test]
async fn signing_out_waits_for_the_renewal_and_stays_signed_out() {
    let server = answering(TOKEN_PATH, 200, renewed()).await;
    let keyring = Keyring::default();
    expired_session(&keyring);
    let dir = folder();
    let secrets = secrets(&keyring, &server, &dir);
    let ctx = Context::local();
    let data = SqliteRepository::open(&dir.join("cache.db")).unwrap();
    let config = LocalConfig::new(Some(dir.clone()));
    let github = GitHubClient::new().unwrap();
    let authorizer = DeviceFlow::default();
    let lock = LocalState::new(Some(dir.clone()));
    let app = GitHubApp {
        identity: &github,
        secrets: &secrets,
        data: &data,
        config: &config,
        authorizer: &authorizer,
        clock: &At(500),
        lock: &lock,
    };

    let (_, signed_out) = tokio::join!(secrets.token(&ctx, "example-user"), async {
        // La renovación ya ha salido y aún no ha vuelto.
        tokio::time::sleep(Duration::from_millis(8)).await;
        app.sign_out(&ctx).await
    });

    signed_out.unwrap();
    assert_eq!(keyring.get("@github-app"), None);
    assert_eq!(app.session(&ctx).await.unwrap(), SessionState::None);
}

#[tokio::test]
async fn a_revoked_session_is_marked_and_not_asked_about_again() {
    for error in ["bad_refresh_token", "incorrect_client_credentials"] {
        let server = answering(TOKEN_PATH, 200, json!({ "error": error })).await;
        let keyring = Keyring::default();
        expired_session(&keyring);
        let dir = folder();
        let secrets = secrets(&keyring, &server, &dir);
        let ctx = Context::local();

        for _ in 0..5 {
            secrets.token(&ctx, "example-user").await.unwrap();
        }

        assert_eq!(bodies(&server).await.len(), 1, "{error}");
        let data = SqliteRepository::open(&dir.join("cache.db")).unwrap();
        let config = LocalConfig::new(Some(dir.clone()));
        let github = GitHubClient::new().unwrap();
        let lock = LocalState::new(Some(dir.clone()));
        let app = GitHubApp {
            identity: &github,
            secrets: &secrets,
            data: &data,
            config: &config,
            authorizer: &DeviceFlow::default(),
            clock: &At(500),
            lock: &lock,
        };
        assert_eq!(app.session(&ctx).await.unwrap(), SessionState::Expired);
    }
}

/// Concede, pero la persona cancela mientras la consulta está en vuelo.
struct CancelledMidway(Arc<Notify>);

impl DeviceAuthorizer for CancelledMidway {
    async fn start(&self, _: &str) -> Result<DeviceCode, AuthError> {
        Err(AuthError::Network)
    }

    async fn poll(&self, _: &str, _: &SecretString) -> Result<Poll, AuthError> {
        self.0.notify_one();
        Ok(Poll::Granted(AppTokens {
            access: access("new").into(),
            access_expires_in: None,
            refresh: None,
            refresh_expires_in: None,
        }))
    }

    async fn refresh(&self, _: &str, _: &SecretString) -> Result<AppTokens, AuthError> {
        Err(AuthError::Network)
    }
}

#[tokio::test]
async fn a_login_cancelled_while_asking_stores_nothing() {
    let dir = folder();
    let data = SqliteRepository::open(&dir.join("cache.db")).unwrap();
    let config = LocalConfig::new(Some(dir.clone()));
    let keyring = Keyring::default();
    let github = GitHubClient::new().unwrap();
    let cancel = Arc::new(Notify::new());
    let authorizer = CancelledMidway(Arc::clone(&cancel));
    let lock = LocalState::new(Some(dir.clone()));
    let app = GitHubApp {
        identity: &github,
        secrets: &keyring,
        data: &data,
        config: &config,
        authorizer: &authorizer,
        clock: &At(0),
        lock: &lock,
    };
    let code = DeviceCode {
        device_code: "device-1".into(),
        user_code: "ABCD-1234".to_owned(),
        verification_uri: GitHubUrl::parse("https://github.com/login/device").unwrap(),
        expires_in: Duration::from_mins(15),
        interval: Duration::from_secs(5),
    };
    tokio::time::pause();

    let result = app
        .wait(&Context::local(), "Iv1.example", &code, cancel.notified())
        .await;

    assert_eq!(result, Err(LoginError::Cancelled));
    assert_eq!(keyring.get("@github-app"), None);
}

/// Contesta lo de la lista, en orden, sin red.
struct Scripted(Mutex<Vec<Poll>>, AtomicUsize);

impl DeviceAuthorizer for Scripted {
    async fn start(&self, _: &str) -> Result<DeviceCode, AuthError> {
        Err(AuthError::Network)
    }

    async fn poll(&self, _: &str, _: &SecretString) -> Result<Poll, AuthError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        let mut answers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(if answers.is_empty() {
            Poll::Pending
        } else {
            answers.remove(0)
        })
    }

    async fn refresh(&self, _: &str, _: &SecretString) -> Result<AppTokens, AuthError> {
        Err(AuthError::Network)
    }
}

#[tokio::test]
async fn waits_as_github_says_until_granted_expired_or_cancelled() {
    let dir = folder();
    let data = SqliteRepository::open(&dir.join("cache.db")).unwrap();
    let config = LocalConfig::new(Some(dir.clone()));
    let keyring = Keyring::default();
    let github = GitHubClient::new().unwrap();
    let state = LocalState::new(Some(dir.clone()));
    let code = |expires: u64| DeviceCode {
        device_code: "device-1".into(),
        user_code: "ABCD-1234".to_owned(),
        verification_uri: GitHubUrl::parse("https://github.com/login/device").unwrap(),
        expires_in: Duration::from_secs(expires),
        interval: Duration::from_secs(5),
    };
    let ctx = Context::local();
    tokio::time::pause();
    let run = async |answers: Vec<Poll>, expires: u64| {
        let authorizer = Scripted(Mutex::new(answers), AtomicUsize::new(0));
        let app = GitHubApp {
            identity: &github,
            secrets: &keyring,
            data: &data,
            config: &config,
            authorizer: &authorizer,
            clock: &At(0),
            lock: &state,
        };
        let started = tokio::time::Instant::now();
        let result = app
            .wait(&ctx, "Iv1.example", &code(expires), std::future::pending())
            .await;
        let asked = authorizer.1.load(Ordering::Relaxed);
        (result, asked, started.elapsed().as_secs())
    };

    let granted = Poll::Granted(AppTokens {
        access: access("new").into(),
        access_expires_in: None,
        refresh: None,
        refresh_expires_in: None,
    });
    // 5 s, y tras «más despacio», 10 s.
    let (result, asked, seconds) = run(vec![Poll::SlowDown(None), granted], 900).await;
    assert_eq!((result, asked, seconds), (Ok(()), 2, 15));
    assert!(keyring.get("@github-app").is_some());
    let (result, asked, _) = run(vec![], 12).await;
    assert_eq!((result, asked), (Err(LoginError::Expired), 2));
    let (result, _, _) = run(vec![Poll::Denied], 900).await;
    assert_eq!(result, Err(LoginError::Denied));

    let authorizer = Scripted(Mutex::default(), AtomicUsize::new(0));
    let app = GitHubApp {
        identity: &github,
        secrets: &keyring,
        data: &data,
        config: &config,
        authorizer: &authorizer,
        clock: &At(0),
        lock: &state,
    };
    let cancelled = app
        .wait(&ctx, "Iv1.example", &code(900), std::future::ready(()))
        .await;
    assert_eq!(cancelled, Err(LoginError::Cancelled));
    assert_eq!(authorizer.1.load(Ordering::Relaxed), 0);
    fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn an_app_session_lists_the_repositories_of_its_installation() {
    let server = MockServer::start().await;
    let installations = json!({ "total_count": 1, "installations": [{
        "id": 7, "account": { "id": 10, "login": "example-user", "type": "User" },
        "repository_selection": "selected"
    }]});
    let repos = json!({ "total_count": 1, "repositories": [{
        "id": 1, "name": "visible-repo", "owner": { "login": "example-user" }, "private": false
    }]});
    let organization = json!({ "id": 20, "login": "example-org", "type": "Organization" });
    for (route, body) in [
        ("/users/example-org", organization),
        ("/user/installations", installations),
        ("/user/installations/7/repositories", repos),
    ] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }
    let github = GitHubClient::with(Config {
        base: Box::leak(server.uri().into_boxed_str()),
        insecure: true,
        ..Config::default()
    })
    .unwrap();
    let token: SecretString = access("new").into();
    let account = |owner: &str| Account {
        id: AccountId(10),
        owner: owner.to_owned(),
        owner_type: OwnerType::User,
        expires_at: None,
        access: AccessState::Granted,
    };

    let found = github.installations(&token).await.unwrap();
    let listed = github
        .repos(&account("example-user"), &token)
        .await
        .unwrap();

    assert_eq!(found[0].owner, "example-user");
    assert!(!found[0].all_repositories);
    assert_eq!(listed[0].name, "visible-repo");
    // Con la sesión de la aplicación no se sondea si la organización aprobó nada.
    let identity = github.identify("example-org", &token).await.unwrap();
    assert_eq!(identity.access, AccessState::Granted);
    // Donde no está instalada no hay permiso, y no se pregunta por sus repositorios.
    assert!(github.repos(&account("other-owner"), &token).await.is_err());
    let requests = server.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| request.method.as_str() == "GET")
    );
}
