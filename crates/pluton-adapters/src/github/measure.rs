//! Medición del sondeo con 200 repositorios sin cambios: el planificador, el cliente y la caché SQLite reales contra un
//! servidor local: se llena la caché durante 5 minutos simulados y se mide la hora siguiente. Todos los datos son
//! sintéticos.
//!
//! `cargo test -p pluton-adapters measures -- --nocapture` enseña las cifras. Para medir con ejecuciones del tamaño de
//! las de GitHub hay que compilar optimizado y sin aserciones de depuración (`CARGO_PROFILE_TEST_OPT_LEVEL=3`,
//! `CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=false`): sin optimizar, interpretar 240 MB alarga la prueba. El relleno solo
//! cambia los bytes descargados, no las peticiones ni la memoria retenida.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]
#![expect(
    clippy::unused_async_trait_impl,
    reason = "los puertos son asíncronos y los falsos responden al instante"
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pluton_application::ports::{
    Clock, ConfigError, ConfigRepository, DataRepository, SecretError, SecretStore,
};
use pluton_application::{
    ConnectAccount, Context, GetRunDetail, PassOutcome, ReadStepLog, Scheduler, StepLog, StepRef,
    SyncData,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::id::{AccountId, JobId, RepoId, RunId};
use pluton_domain::labels::LabelRules;
use pluton_domain::preferences::Preferences;
use pluton_domain::time::Timestamp;
use secrecy::SecretString;
use serde_json::{Value, json};
use tokio::time::Instant;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::{Config, GitHubClient};
use crate::SqliteRepository;

const REPOS: usize = 200;
/// Los primeros tienen actividad esta semana y, de ellos, los primeros una ejecución en marcha.
const ACTIVE: usize = 23;
const RUNNING: usize = 3;
/// 2026-12-27T10:00:00Z.
const START: i64 = 1_798_365_600;
const TICK: Duration = Duration::from_secs(5);
/// Relleno de cada ejecución: la real incluye dos objetos de repositorio completos.
const RUN_FILLER: usize = if cfg!(debug_assertions) {
    1_000
} else {
    12_000
};

#[derive(Default)]
struct Counters {
    total: AtomicUsize,
    /// Las que cuentan para el límite primario: todo lo que no es 304.
    counted: AtomicUsize,
    refused: AtomicUsize,
    body_bytes: AtomicUsize,
}

struct GitHub {
    counters: Arc<Counters>,
    base: String,
}

/// Lo que GitHub envía de más en cada objeto y el cliente no lee.
fn filler(bytes: usize) -> Value {
    Value::String("x".repeat(bytes))
}

fn repo_number(name: &str) -> usize {
    name.trim_start_matches("project-").parse().unwrap()
}

fn repo_json(number: usize) -> Value {
    let pushed = if number < ACTIVE {
        "2026-12-26T10:00:00Z"
    } else {
        "2026-10-01T10:00:00Z"
    };
    json!({
        "id": 1000 + number, "name": format!("project-{number:03}"), "owner": { "login": "example-user" },
        "private": true, "visibility": "private", "default_branch": "main", "archived": false, "pushed_at": pushed,
        "extra": filler(5_000),
    })
}

/// 100 ejecuciones. Las de la rama principal son otras, para medir el peor caso de memoria: nada coincide.
fn runs_json(number: usize, first: usize) -> Value {
    let runs: Vec<Value> = (first..first + 100)
        .map(|index| {
            let running = number < RUNNING && index == 0;
            let at = "2026-09-01T10:00:00Z";
            json!({
                "id": (1000 + number) * 1000 + index, "name": "Continuous integration",
                "head_branch": "main", "head_sha": "0123456789abcdef0123456789abcdef01234567", "event": "push",
                "actor": { "login": "example-user" },
                "status": if running { "in_progress" } else { "completed" },
                "conclusion": if running { Value::Null } else { json!("success") },
                "run_started_at": at, "created_at": at, "updated_at": at,
                "html_url": format!("https://github.com/example-user/project-{number:03}/actions/runs/{index}"),
                "repository": filler(RUN_FILLER),
            })
        })
        .collect();
    json!({ "total_count": 100, "workflow_runs": runs })
}

fn pulls_json(number: usize) -> Value {
    let count = if number < 40 { 5 } else { 0 };
    let pulls: Vec<Value> = (0..count)
        .map(|index| {
            json!({
                "id": (1000 + number) * 100 + index, "number": index + 1, "title": "Update an example dependency",
                "user": { "login": "example-user" }, "draft": false,
                "head": { "ref": "feature/example", "sha": "0123456789abcdef0123456789abcdef01234567" },
                "html_url": format!("https://github.com/example-user/project-{number:03}/pull/{index}"),
                "base": filler(18_000),
            })
        })
        .collect();
    Value::Array(pulls)
}

fn alerts_json(number: usize) -> Value {
    let count = if number % 3 == 0 { 3 } else { 0 };
    let alerts: Vec<Value> = (0..count)
        .map(|index| {
            json!({
                "number": index + 1, "state": "open", "created_at": "2026-09-01T10:00:00Z",
                "security_advisory": { "summary": "Example advisory about a dependency", "severity": "high" },
                "html_url": format!("https://github.com/example-user/project-{number:03}/security/{index}"),
                "dependency": { "package": { "name": "example" }, "manifest_path": filler(3_000) },
            })
        })
        .collect();
    Value::Array(alerts)
}

fn deployments_json(number: usize) -> Value {
    let count = if number < 40 { 10 } else { 0 };
    let deployments: Vec<Value> = (0..count)
        .map(|index| {
            json!({
                "id": (1000 + number) * 100 + index,
                "environment": if index % 2 == 0 { "production" } else { "staging" },
                "ref": "0123456789abcdef0123456789abcdef01234567", "creator": { "login": "example-user" },
                "created_at": "2026-09-01T10:00:00Z", "payload": filler(2_000),
            })
        })
        .collect();
    Value::Array(deployments)
}

impl GitHub {
    /// El cuerpo, o la negativa. Una de cada cuatro tiene las alertas desactivadas y tres de cada cuatro, los
    /// secretos.
    fn route(&self, request: &Request) -> Result<(Value, Option<String>), (u16, &'static str)> {
        let path = request.url.path();
        let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        Ok(match segments.as_slice() {
            ["users", _] => (
                json!({ "id": 1, "login": "example-user", "type": "User" }),
                None,
            ),
            ["user"] => (json!({ "login": "example-user" }), None),
            ["user", "repos"] => {
                let page: usize = request
                    .url
                    .query_pairs()
                    .find(|(name, _)| name == "page")
                    .map_or(1, |(_, value)| value.parse().unwrap());
                let first = (page - 1) * 100;
                let repos = (first..REPOS.min(first + 100)).map(repo_json).collect();
                let next = (first + 100 < REPOS)
                    .then(|| format!("<{}/user/repos?page={}>; rel=\"next\"", self.base, page + 1));
                (Value::Array(repos), next)
            }
            // Como en un repositorio con más de 100 ejecuciones: hay página siguiente.
            ["repos", _, name, "actions", "runs"] => {
                let next = format!("<{}{path}?page=2>; rel=\"next\"", self.base);
                let branch = request.url.query_pairs().any(|(name, _)| name == "branch");
                let first = if branch { 100 } else { 0 };
                (runs_json(repo_number(name), first), Some(next))
            }
            ["repos", _, name, "pulls"] => (pulls_json(repo_number(name)), None),
            ["repos", _, name, "dependabot", "alerts"] => match repo_number(name) {
                number if number % 4 == 1 => {
                    return Err((403, "Dependabot alerts are disabled for this repository."));
                }
                number => (alerts_json(number), None),
            },
            ["repos", _, name, "secret-scanning", "alerts"] => {
                if repo_number(name) % 4 != 0 {
                    return Err((404, "Secret scanning is disabled on this repository."));
                }
                (json!([]), None)
            }
            ["repos", _, name, "deployments"] => (deployments_json(repo_number(name)), None),
            ["repos", _, _, "deployments", _, "statuses"] => {
                (json!([{ "state": "success" }]), None)
            }
            _ => return Err((500, "unexpected route")),
        })
    }
}

impl Respond for GitHub {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let counters = &self.counters;
        counters.total.fetch_add(1, Ordering::Relaxed);
        // Nada cambia: la etiqueta solo depende de la dirección.
        let etag = format!(
            "\"{}?{}\"",
            request.url.path(),
            request.url.query().unwrap_or("")
        );
        if request
            .headers
            .get("if-none-match")
            .is_some_and(|sent| sent.as_bytes() == etag.as_bytes())
        {
            return ResponseTemplate::new(304);
        }
        counters.counted.fetch_add(1, Ordering::Relaxed);
        match self.route(request) {
            Ok((body, link)) => {
                let body = serde_json::to_vec(&body).unwrap();
                counters.body_bytes.fetch_add(body.len(), Ordering::Relaxed);
                let response = ResponseTemplate::new(200)
                    .insert_header("etag", etag.as_str())
                    .set_body_raw(body, "application/json");
                match link {
                    Some(link) => response.insert_header("link", link.as_str()),
                    None => response,
                }
            }
            Err((status, message)) => {
                counters.refused.fetch_add(1, Ordering::Relaxed);
                ResponseTemplate::new(status).set_body_json(json!({ "message": message }))
            }
        }
    }
}

/// Valor centinela: no puede acabar en ningún archivo.
const TOKEN: &str = "fake-token-SENTINEL";

struct Tokens;

impl SecretStore for Tokens {
    async fn token(&self, _: &Context, _: &str) -> Result<Option<SecretString>, SecretError> {
        Ok(Some(SecretString::from(TOKEN)))
    }

    async fn set_token(&self, _: &Context, _: &str, _: &SecretString) -> Result<(), SecretError> {
        Ok(())
    }

    async fn delete_token(&self, _: &Context, _: &str) -> Result<(), SecretError> {
        Ok(())
    }
}

struct NoLabels;

impl ConfigRepository for NoLabels {
    async fn label_rules(&self, _: &Context) -> Result<LabelRules, ConfigError> {
        Ok(LabelRules::default())
    }

    async fn preferences(&self, _: &Context) -> Result<Preferences, ConfigError> {
        Ok(Preferences::default())
    }
}

/// La hora real avanza lo mismo que el reloj en pausa de Tokio.
struct PausedClock(Instant);

impl Clock for PausedClock {
    fn now(&self) -> Timestamp {
        Timestamp(START + i64::try_from(self.0.elapsed().as_secs()).unwrap())
    }
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

async fn serve(server: &MockServer, route: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(wiremock::matchers::path(route))
        .respond_with(response)
        .mount(server)
        .await;
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

const SECRET: &str = "leaked-value-SENTINEL";
const LOG: &str = "ci-log-SENTINEL";
const TITLE: &str = "visible-title-SENTINEL";

/// Un repositorio con un dato de cada clase, un secreto filtrado y el registro de un paso.
async fn serve_one_repository(server: &MockServer) {
    let base = "/repos/example-user/project-000";
    let ok = |body: Value| ResponseTemplate::new(200).set_body_json(body);
    let link = "https://github.com/example-user/project-000/x";
    let at = "2026-09-01T10:00:00Z";
    for (route, body) in [
        (
            "/users/example-user".to_owned(),
            json!({ "id": 1, "login": "example-user", "type": "User" }),
        ),
        ("/user".to_owned(), json!({ "login": "example-user" })),
        ("/user/repos".to_owned(), json!([repo_json(0)])),
        (
            format!("{base}/pulls"),
            json!([{
                "id": 5, "number": 1, "title": TITLE, "head": { "ref": "x", "sha": "abc" }, "html_url": link,
            }]),
        ),
        (format!("{base}/dependabot/alerts"), json!([])),
        (
            format!("{base}/secret-scanning/alerts"),
            json!([{
                "number": 1, "secret_type": "example", "secret": SECRET, "html_url": link, "created_at": at,
            }]),
        ),
        (
            format!("{base}/actions/runs"),
            json!({ "workflow_runs": [{
            "id": 9, "head_sha": "abc", "event": "push", "status": "completed", "conclusion": "success",
            "html_url": link,
        }] }),
        ),
        (
            format!("{base}/actions/runs/9/jobs"),
            json!({ "total_count": 1, "jobs": [{
            "id": 11, "run_id": 9, "name": "test", "steps": [{ "number": 1, "name": "build" }],
        }] }),
        ),
        (format!("{base}/deployments"), json!([])),
    ] {
        serve(server, &route, ok(body)).await;
    }
    let log_route = format!("{base}/actions/jobs/11/steps/1/logs");
    serve(
        server,
        &log_route,
        ResponseTemplate::new(200).set_body_string(LOG),
    )
    .await;
}

/// El recorrido completo y después se leen los bytes de la base y de sus acompañantes.
#[tokio::test]
async fn neither_the_token_nor_secrets_nor_ci_logs_reach_the_cache_files() {
    let server = MockServer::start().await;
    serve_one_repository(&server).await;
    let client = GitHubClient::with(Config {
        base: Box::leak(server.uri().into_boxed_str()),
        insecure: true,
        ..Config::default()
    })
    .unwrap();
    let folder =
        Folder(std::env::temp_dir().join(format!("pluton-sentinel-{}", std::process::id())));
    let data = SqliteRepository::open(&folder.0.join("cache.db")).unwrap();
    let ctx = Context::local();
    let clock = PausedClock(Instant::now());

    ConnectAccount {
        identity: &client,
        secrets: &Tokens,
        data: &data,
        config: &NoLabels,
    }
    .execute(&ctx, "example-user", SecretString::from(TOKEN))
    .await
    .unwrap();
    let report = SyncData {
        identity: &client,
        github: &client,
        secrets: &Tokens,
        data: &data,
        config: &NoLabels,
        clock: &clock,
    }
    .execute(&ctx)
    .await
    .unwrap();
    assert_eq!(report.failures, []);
    let detail = GetRunDetail {
        ci: &client,
        secrets: &Tokens,
        data: &data,
        config: &NoLabels,
        clock: &clock,
    }
    .execute(&ctx, RepoId(1000), RunId(9))
    .await
    .unwrap();
    assert_eq!(detail.jobs.len(), 1);
    let log = ReadStepLog {
        ci: &client,
        secrets: &Tokens,
        data: &data,
        config: &NoLabels,
    }
    .execute(
        &ctx,
        StepRef {
            repo: RepoId(1000),
            run: RunId(9),
            job: JobId(11),
            step: 1,
        },
    )
    .await
    .unwrap();
    assert!(matches!(&log, StepLog::Available { log, .. } if log.text == LOG));
    assert_eq!(data.alerts(&ctx).await.unwrap().len(), 1);

    let files: Vec<PathBuf> = std::fs::read_dir(&folder.0)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert!(
        files
            .iter()
            .any(|file| file.to_string_lossy().ends_with("-wal")),
        "{files:?}"
    );
    let bytes: Vec<u8> = files
        .iter()
        .flat_map(|file| std::fs::read(file).unwrap())
        .collect();
    // Control: lo que sí se guarda se encuentra así.
    assert!(contains(&bytes, TITLE));
    for sentinel in [TOKEN, SECRET, LOG] {
        assert!(!contains(&bytes, sentinel), "{sentinel}");
    }
}

#[tokio::test(start_paused = true)]
async fn measures_an_hour_of_polling_200_unchanged_repositories() {
    // Mientras haya una tarea bloqueante el reloj en pausa no salta solo: la E/S local no parece un tiempo de espera
    // agotado. Se suelta al acabar.
    let (release, held) = std::sync::mpsc::channel::<()>();
    let inhibitor = tokio::task::spawn_blocking(move || held.recv());

    let server = MockServer::builder()
        .disable_request_recording()
        .start()
        .await;
    let counters = Arc::new(Counters::default());
    Mock::given(method("GET"))
        .respond_with(GitHub {
            counters: Arc::clone(&counters),
            base: server.uri(),
        })
        .mount(&server)
        .await;
    let client = GitHubClient::with(Config {
        base: Box::leak(server.uri().into_boxed_str()),
        insecure: true,
        // El reloj solo avanza entre pasadas: una espera dentro de una no acabaría. El turno tiene su prueba.
        gap: Duration::ZERO,
        ..Config::default()
    })
    .unwrap();

    let folder =
        Folder(std::env::temp_dir().join(format!("pluton-measure-{}", std::process::id())));
    let data = SqliteRepository::open(&folder.0.join("cache.db")).unwrap();
    let ctx = Context::local();
    let account = Account {
        id: AccountId(1),
        owner: "example-user".to_owned(),
        owner_type: OwnerType::User,
        expires_at: None,
        access: AccessState::Granted,
    };
    data.save_account(&ctx, &account).await.unwrap();
    let clock = PausedClock(Instant::now());
    let sync = SyncData {
        identity: &client,
        github: &client,
        secrets: &Tokens,
        data: &data,
        config: &NoLabels,
        clock: &clock,
    };
    let mut scheduler = Scheduler::new(sync, ctx.clone());
    let started = std::time::Instant::now();

    let read = || {
        [
            &counters.total,
            &counters.counted,
            &counters.refused,
            &counters.body_bytes,
        ]
        .map(|counter| counter.load(Ordering::Relaxed))
    };
    let mut phases = Vec::new();
    for (phase, ticks) in [("fill (5 min)", 60), ("steady hour", 720)] {
        let before = read();
        let mut per_tick = Vec::with_capacity(ticks);
        for _ in 0..ticks {
            let sent = read()[0];
            if let Some(outcome) = scheduler.tick(true).await {
                let PassOutcome::Done(report) = outcome else {
                    panic!("{outcome:?}");
                };
                assert_eq!(report.failures, []);
            }
            per_tick.push(read()[0] - sent);
            tokio::time::advance(TICK).await;
        }
        let after = read();
        let [total, counted, refused, bytes] = std::array::from_fn(|i| after[i] - before[i]);
        let worst_minute: usize = per_tick.windows(12).map(|w| w.iter().sum()).max().unwrap();
        let (entries, retained) = client.transport.cache_usage();
        eprintln!(
            "{phase}: requests={total} counted={counted} refused={refused} worst_minute={worst_minute} \
             body_bytes={bytes} cache_entries={entries} cache_weight={retained} elapsed={:?}",
            started.elapsed()
        );
        // El tope por minuto lo pone el turno, aquí apagado; lo que se mide es que no se pida de más.
        assert!(total < 6_000, "{phase}: {total}");
        phases.push((counted, refused, retained));
    }
    assert_eq!(data.repos(&ctx).await.unwrap().len(), REPOS);
    // Las recientes y las de la rama principal.
    assert_eq!(data.runs(&ctx).await.unwrap().len(), REPOS * 200);
    drop(release);
    drop(inhibitor.await);

    let (counted, refused, retained) = phases[1];
    assert!(counted < 2_500, "{counted}");
    // Sin cambios no se vuelve a descargar nada: aparte de las negativas solo cuenta la última página de la lista de
    // repositorios, que al estar llena no se revalida (una vez por descubrimiento).
    assert!(counted - refused <= 12, "{counted} {refused}");
    assert!(retained <= Config::default().cache_bytes, "{retained}");
}
