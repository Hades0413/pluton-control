//! Lo excluido nunca sale: los casos de uso con el cliente, la caché SQLite y `labels.toml` reales contra un servidor
//! local que contesta a todo, también a lo excluido. Basta una petición con su nombre para fallar.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]
#![expect(
    clippy::unused_async_trait_impl,
    reason = "los puertos son asíncronos y los falsos responden al instante"
)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pluton_application::ports::{DataRepository, RepoResource, SecretError, SecretStore};
use pluton_application::{
    AppError, ConnectAccount, ConnectedAccount, Context, GetAuditReport, GetDataStatus, GetDetail,
    GetExpirations, GetInventory, GetRunDetail, GetTodayInbox, ListDeployments, ListRepoHealth,
    ReadStepLog, RunAudit, Scheduler, SchedulerStatus, StepRef, SyncData, SyncScope, WatchCi,
};
use pluton_domain::detail::SecretCode;
use pluton_domain::id::{AccountId, JobId, RepoId, RunId};
use pluton_domain::sync::Resource;
use pluton_domain::time::Timestamp;
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};
use tokio::sync::watch;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::{Config, GitHubClient};
use crate::{LocalConfig, SqliteRepository, SystemClock};

/// Lo que llevan en el nombre el repositorio y la organización que se excluyen.
const HIDDEN: &str = "hidden";
const EXCLUDE: &str = "exclude = [\"example-user/hidden-repo\", \"hidden-org\"]\n";

/// Lo que hay en los archivos: no puede acabar en disco.
const IN_FILE: &str = "DISK-SENTINEL";

const VISIBLE: RepoId = RepoId(1);
const SECRET: RepoId = RepoId(2);
const IN_HIDDEN_ORG: RepoId = RepoId(3);

#[derive(Default)]
struct Keyring(Mutex<HashMap<String, String>>);

impl Keyring {
    fn tokens(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SecretStore for Keyring {
    async fn token(&self, _: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        Ok(self.tokens().get(owner).cloned().map(SecretString::from))
    }

    async fn set_token(
        &self,
        _: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        let token = token.expose_secret().to_owned();
        self.tokens().insert(owner.to_owned(), token);
        Ok(())
    }

    async fn delete_token(&self, _: &Context, owner: &str) -> Result<(), SecretError> {
        self.tokens().remove(owner);
        Ok(())
    }
}

/// Los repositorios de cada propietario: id, nombre y si es privado.
type Listed = &'static [(u64, &'static str, bool)];

const OWN: Listed = &[(2, "hidden-repo", true), (1, "visible-repo", false)];
const ORG: Listed = &[(3, "org-tool", true)];

fn listed(owner: &str, repos: Listed) -> Value {
    repos
        .iter()
        .map(|&(id, name, private)| {
            json!({
                "id": id, "name": name, "owner": { "login": owner }, "private": private,
                "default_branch": "main", "pushed_at": "2026-12-27T10:00:00Z"
            })
        })
        .collect()
}

/// Una respuesta creíble para cualquier ruta. Con `broken`, los datos de los repositorios fallan.
fn answer(path: &str, own: Listed, broken: bool) -> ResponseTemplate {
    let ok = |body: &Value| ResponseTemplate::new(200).set_body_json(body);
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match parts.as_slice() {
        ["users", "example-user"] => {
            ok(&json!({ "id": 10, "login": "example-user", "type": "User" }))
        }
        ["users", "hidden-org"] => {
            ok(&json!({ "id": 20, "login": "hidden-org", "type": "Organization" }))
        }
        ["user"] => ok(&json!({ "login": "example-user" })),
        ["user", "repos"] => ok(&listed("example-user", own)),
        ["orgs", "hidden-org", "repos"] => ok(&listed("hidden-org", ORG)),
        _ if broken => ResponseTemplate::new(500),
        ["repos", _, name, "actions", "runs"] => {
            // Cada repositorio tiene una ejecución en marcha, con su mismo número.
            let id = match *name {
                "visible-repo" => 1,
                "hidden-repo" => 2,
                _ => 3,
            };
            ok(&json!({ "total_count": 1, "workflow_runs": [{
                "id": id, "name": "build", "head_branch": "main", "head_sha": "abc", "event": "push",
                "status": "in_progress", "run_started_at": "2026-12-27T10:00:00Z",
                "html_url": "https://github.com/example-user/example/actions/runs/1"
            }]}))
        }
        ["repos", _, _, "actions", "runs", run, "jobs"] => {
            ok(&json!({ "total_count": 1, "jobs": [{
                "id": 7, "run_id": run.parse::<u64>().unwrap(), "name": "test", "status": "completed",
                "conclusion": "success", "labels": [], "steps": []
            }]}))
        }
        ["repos", .., "logs"] => ResponseTemplate::new(404),
        ["repos", _, _, "secret-scanning", "alerts", _, "locations"] => ok(&json!([{
            "type": "commit", "details": {
                "path": "a.txt", "start_line": 1, "end_line": 1, "start_column": 1, "end_column": 2,
                "blob_sha": "1111111111111111111111111111111111111111",
                "commit_sha": "2222222222222222222222222222222222222222"
            }
        }])),
        ["repos", _, _, "git", "trees", ..] => ok(&json!({ "truncated": false, "tree": [
            { "path": ".github/workflows/ci.yml", "type": "blob", "sha": "3333" },
            { "path": "README.md", "type": "blob", "sha": "4444" }
        ]})),
        ["repos", _, _, "branches", _] => ok(&json!({ "protected": false })),
        ["repos", _, _, "git", "blobs", _] => {
            ResponseTemplate::new(200).set_body_string(format!("greet(\"{IN_FILE}\")\n"))
        }
        ["repos", _, _, "git", "commits", _] => ok(&json!({})),
        ["repos", _, _, "dependabot" | "secret-scanning", "alerts", _] => ok(&json!({
            "number": 1, "created_at": "2026-12-27T10:00:00Z",
            "html_url": "https://github.com/example-user/example/security/1"
        })),
        ["repos", _, _, "pulls", _] => ok(&json!({
            "number": 1, "title": "Example", "head": { "ref": "feature", "sha": "abc" },
            "base": { "ref": "main" }, "html_url": "https://github.com/example-user/example/pull/1"
        })),
        ["repos", ..] => ok(&json!([])),
        _ => ResponseTemplate::new(404),
    }
}

async fn serve(server: &MockServer, own: Listed, broken: bool) {
    server.reset().await;
    Mock::given(method("GET"))
        .respond_with(move |request: &Request| answer(request.url.path(), own, broken))
        .mount(server)
        .await;
}

async fn paths(server: &MockServer) -> Vec<String> {
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .map(|request| request.url.path().to_owned())
        .collect()
}

/// Ninguna petición nombra lo excluido; y sí se ha pedido algo, o la comprobación no diría nada.
async fn assert_nothing_hidden(server: &MockServer) {
    // Y todo lo pedido a la API es de lectura.
    let requests = server.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| request.method.as_str() == "GET")
    );
    let sent = paths(server).await;
    let leaked: Vec<&String> = sent
        .iter()
        .filter(|path| path.to_ascii_lowercase().contains(HIDDEN))
        .collect();
    assert!(
        leaked.is_empty(),
        "excluded names were requested: {leaked:?}"
    );
}

struct App {
    dir: PathBuf,
    github: GitHubClient,
    secrets: Keyring,
    data: SqliteRepository,
    config: LocalConfig,
    ctx: Context,
}

impl Drop for App {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).ok();
    }
}

impl App {
    fn new(server: &MockServer) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pluton-exclusions-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let github = GitHubClient::with(Config {
            base: Box::leak(server.uri().into_boxed_str()),
            insecure: true,
            ..Config::default()
        })
        .unwrap();
        Self {
            data: SqliteRepository::open(&dir.join("data").join("cache.db")).unwrap(),
            config: LocalConfig::new(Some(dir.clone())),
            secrets: Keyring::default(),
            ctx: Context::local(),
            github,
            dir,
        }
    }

    fn labels(&self, text: &str) {
        fs::write(self.dir.join("labels.toml"), text).unwrap();
    }

    async fn connect(&self, owner: &str) -> Result<ConnectedAccount, AppError> {
        ConnectAccount {
            identity: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
        }
        .execute(&self.ctx, owner, SecretString::from("fake-token"))
        .await
    }

    fn sync(
        &self,
    ) -> SyncData<'_, GitHubClient, GitHubClient, Keyring, SqliteRepository, LocalConfig, SystemClock>
    {
        SyncData {
            identity: &self.github,
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &SystemClock,
        }
    }

    async fn cached_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .data
            .repos(&self.ctx)
            .await
            .unwrap()
            .into_iter()
            .map(|repo| repo.name)
            .collect();
        names.sort();
        names
    }

    /// Todo lo que hacen la aplicación y la CLI (también con `--json`), apuntando además a los identificadores de lo
    /// excluido, como quien se ha quedado con una pantalla antigua.
    async fn exercise(&self) {
        let (ctx, data, config) = (&self.ctx, &self.data, &self.config);
        self.sync().execute(ctx).await.unwrap();
        let every = [VISIBLE, SECRET, IN_HIDDEN_ORG];
        let scope = SyncScope {
            discover: [AccountId(10), AccountId(20)].into(),
            items: every
                .iter()
                .flat_map(|&repo| RepoResource::ALL.map(|resource| (repo, resource)))
                .collect(),
        };
        self.sync().execute_only(ctx, &scope).await.unwrap();
        // Lo que hace la CLI antes de enseñar nada.
        let mut scheduler = Scheduler::new(self.sync(), ctx.clone());
        scheduler.resume().await.unwrap();
        while scheduler.refresh_step().await.is_some() {}

        let watch_ci = WatchCi {
            ci: &self.github,
            secrets: &self.secrets,
            data,
            config,
            clock: &SystemClock,
        };
        watch_ci.execute(ctx, None).await.unwrap();
        let shown = watch_ci.execute(ctx, Some(&every)).await.unwrap();
        assert!(shown.runs.iter().all(|watched| watched.repo.id == VISIBLE));

        for repo in every {
            let run = RunId(repo.0);
            let detail = GetRunDetail {
                ci: &self.github,
                secrets: &self.secrets,
                data,
                config,
                clock: &SystemClock,
            }
            .execute(ctx, repo, run)
            .await;
            let log = ReadStepLog {
                ci: &self.github,
                secrets: &self.secrets,
                data,
                config,
            }
            .execute(
                ctx,
                StepRef {
                    repo,
                    run,
                    job: JobId(7),
                    step: 1,
                },
            )
            .await;
            if repo == VISIBLE {
                assert!(detail.is_ok() && log.is_ok(), "{detail:?} {log:?}");
            } else {
                assert_eq!(detail.unwrap_err(), AppError::NotFound);
                assert_eq!(log.unwrap_err(), AppError::NotFound);
            }
        }

        self.look_at_details(&every).await;

        let today = GetTodayInbox {
            data,
            config,
            clock: &SystemClock,
            triage: &crate::LocalState::default(),
        };
        today.execute(ctx, Duration::from_hours(1)).await.unwrap();
        ListRepoHealth { data, config }.execute(ctx).await.unwrap();
        ListDeployments { data, config }.execute(ctx).await.unwrap();
        GetDataStatus { data, config }
            .execute(ctx, &Resource::ALL)
            .await
            .unwrap();
        self.watch_live(&every).await;
        assert_eq!(self.audit_and_plan().await, ["visible-repo"]);
    }

    /// El auditor, el inventario y el calendario. Devuelve los repositorios que salen en la auditoría.
    async fn audit_and_plan(&self) -> Vec<String> {
        let (ctx, data, config) = (&self.ctx, &self.data, &self.config);
        let state = &crate::LocalState::default();
        let audit = RunAudit {
            github: &self.github,
            secrets: &self.secrets,
            data,
            config,
            clock: &SystemClock,
        };
        // Todo como pendiente, también lo recién mirado.
        let since = Some(Timestamp(i64::MAX));
        let mut tried = HashSet::new();
        audit
            .execute(ctx, since, usize::MAX, &mut tried)
            .await
            .unwrap();
        let report = GetAuditReport {
            data,
            config,
            state,
        }
        .execute(ctx)
        .await
        .unwrap();
        let inventory = GetInventory {
            data,
            config,
            clock: &SystemClock,
            state,
        }
        .execute(ctx)
        .await
        .unwrap();
        let calendar = GetExpirations {
            data,
            config,
            clock: &SystemClock,
            state,
        }
        .execute(ctx)
        .await
        .unwrap();
        assert!(calendar.iter().all(|entry| !entry.name.contains(HIDDEN)));
        let mut names: Vec<String> = report.repos.into_iter().map(|a| a.repo.name).collect();
        assert!(
            inventory
                .suggested
                .iter()
                .all(|candidate| names.contains(&candidate.repo.name))
        );
        names.sort();
        names
    }

    /// El detalle bajo demanda: solo del visible.
    async fn look_at_details(&self, repos: &[RepoId]) {
        let details = GetDetail {
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
        };
        for &repo in repos {
            let dependency = details.dependency_alert(&self.ctx, repo, 1).await;
            let secret = details.secret_alert(&self.ctx, repo, 1).await;
            let pull = details.pull_request(&self.ctx, repo, 1).await;
            let code = details.secret_code(&self.ctx, repo, 1, 0, 1).await;
            if repo == VISIBLE {
                assert!(dependency.is_ok(), "{dependency:?}");
                assert!(secret.is_ok(), "{secret:?}");
                assert!(pull.is_ok(), "{pull:?}");
                assert!(matches!(code, Ok(SecretCode::Shown(_))), "{code:?}");
            } else {
                assert_eq!(dependency.unwrap_err(), AppError::NotFound);
                assert_eq!(secret.unwrap_err(), AppError::NotFound);
                assert_eq!(pull.unwrap_err(), AppError::NotFound);
                assert_eq!(code.unwrap_err(), AppError::NotFound);
            }
        }
    }

    /// El planificador en marcha con alguien mirando cada ejecución.
    async fn watch_live(&self, repos: &[RepoId]) {
        let scheduler = Scheduler::new(self.sync(), self.ctx.clone());
        let live = scheduler.live_runs();
        let watched: Vec<_> = repos
            .iter()
            .map(|&repo| live.watch(repo, RunId(repo.0)))
            .collect();
        let (visible, shown) = watch::channel(true);
        let (status, mut passes) = watch::channel(SchedulerStatus::default());
        let look = async {
            for mut run in watched {
                run.wait_for(|run| run.latest.is_some()).await.unwrap();
            }
            passes.wait_for(|status| status.passes > 0).await.unwrap();
            drop(visible);
        };
        tokio::time::timeout(Duration::from_secs(20), async {
            tokio::join!(scheduler.run(shown, status), look)
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn connecting_never_asks_about_an_excluded_repo() {
    let server = MockServer::start().await;
    serve(&server, OWN, false).await;
    let app = App::new(&server);
    app.labels(EXCLUDE);

    // Alta y vuelta a conectar.
    for _ in 0..2 {
        let connected = app.connect("example-user").await.unwrap();
        // La muestra se rellena con lo que queda: el público responde.
        assert!(connected.readable.contains(&Resource::Runs));
    }

    assert_nothing_hidden(&server).await;
    assert!(
        paths(&server)
            .await
            .iter()
            .any(|p| p.contains("visible-repo"))
    );
}

#[tokio::test]
async fn with_every_repo_excluded_only_the_list_is_readable() {
    let server = MockServer::start().await;
    serve(&server, &[(2, "hidden-repo", true)], false).await;
    let app = App::new(&server);
    app.labels(EXCLUDE);

    let connected = app.connect("example-user").await.unwrap();

    // No se ha comprobado nada más: ni se da por legible ni se ha preguntado.
    assert_eq!(connected.readable, [Resource::Repos]);
    assert_nothing_hidden(&server).await;
}

#[tokio::test]
async fn unreadable_rules_connect_nothing() {
    let server = MockServer::start().await;
    serve(&server, OWN, false).await;
    let app = App::new(&server);
    app.labels("exclude = [");

    let result = app.connect("example-user").await;

    assert!(matches!(result, Err(AppError::Config(_))), "{result:?}");
    assert_eq!(paths(&server).await, [] as [String; 0]);
}

#[tokio::test]
async fn nothing_excluded_from_the_start_is_ever_requested_or_stored() {
    let server = MockServer::start().await;
    serve(&server, OWN, false).await;
    let app = App::new(&server);
    app.labels(EXCLUDE);
    app.connect("example-user").await.unwrap();
    let refused = app.connect("hidden-org").await;
    assert_eq!(refused.unwrap_err(), AppError::OwnerExcluded);

    app.exercise().await;

    assert_nothing_hidden(&server).await;
    assert_eq!(app.cached_names().await, ["visible-repo"]);
    // Tras mirar el código de un secreto, nada del archivo está en disco.
    let mut pending = vec![app.dir.clone()];
    let mut read = 0;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let bytes = fs::read(&path).unwrap();
            read += 1;
            assert!(
                !bytes
                    .windows(IN_FILE.len())
                    .any(|w| w == IN_FILE.as_bytes()),
                "{path:?}"
            );
        }
    }
    assert!(read > 1);
}

#[tokio::test]
async fn what_is_excluded_later_is_not_requested_again_even_with_retries_pending() {
    let server = MockServer::start().await;
    serve(&server, OWN, false).await;
    let app = App::new(&server);
    app.connect("example-user").await.unwrap();
    app.connect("hidden-org").await.unwrap();
    app.sync().execute(&app.ctx).await.unwrap();
    // Con fallos pendientes de reintento en todos.
    serve(&server, OWN, true).await;
    app.sync().execute(&app.ctx).await.unwrap();
    assert_ne!(app.data.repo_failures(&app.ctx).await.unwrap().len(), 0);
    assert_eq!(app.cached_names().await.len(), 3);

    app.labels(EXCLUDE);
    serve(&server, OWN, false).await;
    app.exercise().await;

    assert_nothing_hidden(&server).await;
    assert_eq!(app.cached_names().await, ["visible-repo"]);
}

/// Un propietario oculto en `config.toml` no se sincroniza ni se consulta, pero no se borra nada de él.
#[tokio::test]
async fn a_hidden_owner_is_not_requested_and_keeps_its_cache() {
    let server = MockServer::start().await;
    serve(&server, OWN, false).await;
    let app = App::new(&server);
    app.connect("example-user").await.unwrap();
    app.connect("hidden-org").await.unwrap();
    app.sync().execute(&app.ctx).await.unwrap();
    fs::write(
        app.dir.join("config.toml"),
        "hidden_owners = [\"hidden-org\"]\n",
    )
    .unwrap();
    serve(&server, OWN, false).await;

    app.sync().execute(&app.ctx).await.unwrap();
    let mut scheduler = Scheduler::new(app.sync(), app.ctx.clone());
    scheduler.resume().await.unwrap();
    while scheduler.refresh_step().await.is_some() {}

    // Tampoco se audita, ni sale en la auditoría ni en la limpieza.
    assert_eq!(app.audit_and_plan().await, ["hidden-repo", "visible-repo"]);

    let sent = paths(&server).await;
    assert!(
        paths(&server)
            .await
            .iter()
            .any(|path| path.ends_with("/git/trees/main")),
        "{sent:?}"
    );
    assert!(
        sent.iter().all(|path| !path.contains("hidden-org")),
        "{sent:?}"
    );
    assert_eq!(app.cached_names().await.len(), 3);
}

#[path = "assistant_tests.rs"]
mod assistant;
