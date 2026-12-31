//! Las órdenes como las llama la interfaz, sobre los falsos de la aplicación y una caché real en una carpeta temporal:
//! sin red y sin llavero. Todos los datos son ficticios.

#[path = "../../../crates/pluton-application/tests/use_cases/fakes.rs"]
#[expect(dead_code, reason = "los falsos se comparten con los casos de uso")]
mod fakes;

use std::fmt::Write as _;
use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use crate::insights::Insights;
use fakes::{
    FakeClock, FakeConfig, FakeGitHub, FakeSecrets, Remote, SENTINEL, World, critical, job, leaked,
    repo, run, success,
};
use pluton_adapters::desktop_bus::Pick;
use pluton_adapters::{
    Autostart, FontFamilies, GitCli, LocalConfig, LocalPackages, LocalState, SqliteRepository,
    config_dir,
};
use pluton_application::LocalGit;
use pluton_application::{
    Context, GetRunDetail, GetRunInsight, LiveRuns, RefreshRequests, SecretString, SyncData,
};
use pluton_contract::AiSubjectDto;
use pluton_contract::{ErrorCodeDto, RunUpdateDto};
use pluton_domain::alert::{Alert, AlertKind};
use pluton_domain::ci::{Conclusion, RunStatus, Step};
use pluton_domain::commit::CommitDetail;
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::detail::CodeLine;
use pluton_domain::detail::{ChangedFile, FileStatus};
use pluton_domain::diff::{Diff, DiffHunk, DiffLine, DiffLineKind, NoDiff};
use pluton_domain::graph::{BranchHead, BranchList, Commit};
use pluton_domain::id::{DeploymentId, PullRequestId, RepoId, RunId};
use pluton_domain::insight::{
    HistoryRun, OutlineJob, RunInfo, RunInsight, WorkflowRead, WorkflowSource,
};
use pluton_domain::labels::Scope;
use pluton_domain::link::GitHubUrl;
use pluton_domain::profile::{Contributor, Language, LatestVersion, RepoProfile};
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::{Package, Release};
use pluton_domain::time::Timestamp;
use serde_json::{Value, json};
use tauri::async_runtime::block_on;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewWindow, WebviewWindowBuilder};

use crate::backend::{Core, Ports, code, run_update};
use crate::commands;
use crate::git::GitDesk;
use crate::session::{MAX_WATCHES, Session, parse_id};
use crate::settings::Desktop;
use crate::update::Updater;

/// Respuestas que también comprueban las pruebas de la interfaz. Se regeneran con `UPDATE_FIXTURES=1 cargo test`.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ui/src/transport/fixtures/contract.json"
);

struct Fakes;

impl Ports for Fakes {
    type GitHub = FakeGitHub;
    type Secrets = FakeSecrets;
    type Data = SqliteRepository;
    type Config = FakeConfig;
    type Clock = FakeClock;
}

static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record_link(url: &str) -> io::Result<()> {
    OPENED
        .lock()
        .map_err(|_| io::ErrorKind::Other)?
        .push(url.to_owned());
    Ok(())
}

fn browser_fails(_url: &str) -> io::Result<()> {
    Err(io::ErrorKind::NotFound.into())
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "pluton-desktop-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Self(std::env::temp_dir().join(name))
    }

    fn database(&self) -> PathBuf {
        self.0.join("cache.db")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn step(number: u32, name: &str, running: bool) -> Step {
    Step {
        number,
        name: name.to_owned(),
        status: if running {
            RunStatus::InProgress
        } else {
            RunStatus::Completed(Conclusion::Success)
        },
        started_at: Some(Timestamp(9_999_900)),
        ended_at: (!running).then_some(Timestamp(9_999_950)),
    }
}

fn placed_secret() -> Alert {
    let mut secret = leaked(20, 2);
    secret.kind = AlertKind::SecretScanning {
        secret_type: "example".to_owned(),
        path: Some("config/example.env".to_owned()),
        line: Some(3),
    };
    secret
}

/// Lo que solo se pide al abrir una ejecución o el grafo.
fn seed_insight(remote: &mut Remote) {
    let sha = |digit: char| digit.to_string().repeat(40);
    remote.info = Some(RunInfo {
        title: "Example change".to_owned(),
        number: 12,
        attempt: 1,
        workflow_path: Some(".github/workflows/build.yml".to_owned()),
        workflow_id: 5,
        branch: "main".to_owned(),
        sha: sha('a'),
        commit_message: Some("Example change (#3)".to_owned()),
        author: Some("someone".to_owned()),
        pull_request: None,
    });
    let line = |number, text: &str| CodeLine {
        number,
        text: text.to_owned(),
        flagged: false,
    };
    remote.workflows.insert(
        ".github/workflows/build.yml".to_owned(),
        WorkflowSource {
            read: WorkflowRead::Understood(vec![OutlineJob {
                id: "test".to_owned(),
                ..OutlineJob::default()
            }]),
            content: Ok(vec![line(1, "jobs:"), line(2, "  test:")]),
        },
    );
    let history = |id, conclusion, at| HistoryRun {
        run: RunId(id),
        status: RunStatus::Completed(conclusion),
        title: "Example change".to_owned(),
        sha: sha(if id == 4 { 'b' } else { 'c' }),
        started_at: Some(Timestamp(at)),
        duration: Some(Duration::from_secs(90)),
    };
    remote.history = vec![
        history(3, Conclusion::Success, 1000),
        history(4, Conclusion::Failure, 2000),
    ];
    remote.branches = BranchList {
        branches: vec![BranchHead {
            name: "main".to_owned(),
            sha: sha('a'),
            protected: Some(true),
        }],
        more: false,
    };
    remote.tags = vec![("v1.0.0".to_owned(), sha('a'))];
    seed_overview(&mut *remote);
    remote.commits.insert(
        sha('a'),
        vec![Commit {
            sha: sha('a'),
            parents: Vec::new(),
            message: "Example change (#3)".to_owned(),
            author: Some("someone".to_owned()),
            date: Some(Timestamp(9_000_000)),
        }],
    );
}

fn seed_overview(remote: &mut Remote) {
    let sha = "a".repeat(40);
    let line = |kind, old, new, text: &str| DiffLine {
        kind,
        old,
        new,
        text: text.to_owned(),
    };
    let file = |path: &str, diff| ChangedFile {
        path: path.to_owned(),
        previous_path: None,
        status: FileStatus::Modified,
        additions: 1,
        deletions: 0,
        diff,
    };
    remote.commit_detail = Some(CommitDetail {
        sha: sha.clone(),
        title: "Example change".to_owned(),
        body: "Example body".to_owned(),
        body_truncated: false,
        author: Some("someone".to_owned()),
        committed_at: Some(Timestamp(9_000_000)),
        additions: 1,
        deletions: 0,
        files: vec![
            file(
                "src/lib.rs",
                Diff::Lines {
                    hunks: vec![DiffHunk {
                        header: "@@ -1 +1,2 @@".to_owned(),
                        lines: vec![
                            line(DiffLineKind::Context, Some(1), Some(1), "one"),
                            line(DiffLineKind::Added, None, Some(2), "two"),
                        ],
                    }],
                    truncated: false,
                },
            ),
            file(".env", Diff::Withheld(NoDiff::SecretsFile)),
        ],
        more_files: false,
        verified: Some(true),
        parents: vec!["b".repeat(40)],
    });
    remote.profile = Some(RepoProfile {
        description: Some("Example repository".to_owned()),
        topics: vec!["example".to_owned()],
        license: Some("MIT".to_owned()),
        languages: vec![Language {
            name: "Rust".to_owned(),
            tenths: 1000,
        }],
        stars: 1,
        forks: 0,
        watchers: 1,
        size_kb: 10,
        created_at: Some(Timestamp(1_000_000)),
        pushed_at: Some(Timestamp(9_000_000)),
        latest_release: Some(LatestVersion {
            tag: "v1.0.0".to_owned(),
            name: "First".to_owned(),
            published_at: None,
            url: "https://github.com/example-user/alpha/releases/tag/v1.0.0".to_owned(),
        }),
        recent_commits: vec![Commit {
            sha,
            parents: Vec::new(),
            message: "Example change".to_owned(),
            author: None,
            date: None,
        }],
        contributors: vec![Contributor {
            login: "someone".to_owned(),
            commits: 3,
        }],
        partial: false,
    });
}

/// Dos cuentas ficticias con datos de cada clase, ya en la caché.
fn seeded() -> (Core<Fakes>, Folder) {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.add_owner(2, "example-org");
    world.add_owner(3, "example-new");
    {
        let mut remote = world.remote();
        remote.repos = vec![
            repo(10, 1, "example-user", "alpha"),
            repo(20, 2, "example-org", "beta"),
        ];
        remote.alerts = vec![critical(10, 1), placed_secret()];
        let mut running = run(2, 10, RunStatus::InProgress);
        running.started_at = Some(Timestamp(9_999_900));
        remote.runs = vec![running, success(1, 10)];
        let mut running = job(7, 2);
        running.runner = Some("example-runner".to_owned());
        running.steps = vec![step(1, "Set up", false), step(2, "Test", true)];
        remote.jobs = vec![running];
        remote.deployments = vec![Deployment {
            id: DeploymentId(5),
            repo_id: RepoId(20),
            environment: "production".to_owned(),
            version: "v1".to_owned(),
            state: DeploymentState::Success,
            created_at: Timestamp(9_000_000),
            actor: "someone".to_owned(),
            url: GitHubUrl::token_settings(),
        }];
        remote.pull_requests = vec![PullRequest {
            id: PullRequestId(4),
            repo_id: RepoId(10),
            number: 3,
            title: "Example change".to_owned(),
            author: "someone".to_owned(),
            draft: false,
            branch: "feature/example".to_owned(),
            sha: "abc".to_owned(),
            url: GitHubUrl::token_settings(),
            created_at: None,
        }];
        remote.step_log = Some(Ok("line one\nline two\n".to_owned()));
        seed_insight(&mut remote);
        remote.release = Some(Ok(Some(Release {
            version: "9.0.0".to_owned(),
            published_at: Some(Timestamp(9_000_000)),
            notes: "Example notes".to_owned(),
            notes_truncated: false,
            url: GitHubUrl::token_settings(),
        })));
    }
    let folder = Folder::new();
    let core = Core::<Fakes> {
        data: SqliteRepository::open(&folder.database()).unwrap(),
        github: world.github,
        secrets: world.secrets,
        config: world.config,
        clock: world.clock,
        state: LocalState::new(Some(folder.0.join("state"))),
        cache_recreated: false,
        ai: pluton_adapters::AiHttp::default(),
        chat: crate::assistant::Chat::default(),
        note_files: pluton_adapters::LocalNoteFiles::default(),
        device: pluton_adapters::DeviceFlow::default(),
        login: crate::github_app::Login::default(),
        audit: crate::planning::AuditState::default(),
    };
    block_on(async {
        use crate::backend::Backend;
        for owner in ["example-user", "example-org"] {
            core.connect(owner, SecretString::from(SENTINEL))
                .await
                .unwrap();
        }
        let ctx = Context::local();
        SyncData {
            identity: &core.github,
            github: &core.github,
            secrets: &core.secrets,
            data: &core.data,
            config: &core.config,
            clock: &core.clock,
        }
        .execute(&ctx)
        .await
        .unwrap();
        GetRunDetail {
            ci: &core.github,
            secrets: &core.secrets,
            data: &core.data,
            config: &core.config,
            clock: &core.clock,
        }
        .execute(&ctx, RepoId(10), RunId(2))
        .await
        .unwrap();
    });
    (core, folder)
}

const EXECUTABLE: &str = "/opt/pluton/pluton-control";

fn fake_fonts() -> FontFamilies {
    FontFamilies {
        all: vec!["Example Mono".to_owned(), "Example Sans".to_owned()],
        monospace: vec!["Example Mono".to_owned()],
    }
}

/// Ajustes sobre la carpeta temporal, que hace de carpeta personal: nada real del usuario.
fn settings(folder: &Folder) -> Arc<Desktop> {
    let config_home = folder.0.join(".config");
    Arc::new(Desktop::new(
        LocalConfig::new(config_dir(Some(&config_home), None)),
        Autostart::new(Some(&config_home), None, Some(EXECUTABLE.into())),
        Some(folder.0.clone()),
        fake_fonts,
    ))
}

fn updater(folder: &Folder) -> Updater {
    Updater::new(
        LocalPackages::assume(Some(folder.0.join("updates")), true),
        Some(folder.0.clone()),
        record_link,
    )
}

struct App {
    session: Arc<Session>,
    core: Arc<Core<Fakes>>,
    window: WebviewWindow<MockRuntime>,
    // Vive lo que la ventana.
    _running: tauri::App<MockRuntime>,
    folder: Folder,
}

/// Lo que «elige» la persona en el selector: una carpeta de prueba con el mismo nombre en cada aplicación.
fn chosen_folder(
    _title: &'static str,
    _what: Pick,
) -> Pin<Box<dyn Future<Output = Result<Option<PathBuf>, ()>> + Send>> {
    let folder = CHOSEN.lock().unwrap().clone();
    Box::pin(async move { Ok(folder) })
}

static CHOSEN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// `git` de verdad, con `HOME` y lista propios dentro de la carpeta de la prueba.
fn git_desk(folder: &Folder) -> GitDesk {
    let home = folder.0.join("home");
    let env = [
        ("HOME".into(), home.clone().into_os_string()),
        ("PATH".into(), std::env::var_os("PATH").unwrap()),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
    ];
    let state = LocalState::new(Some(folder.0.join("state")));
    GitDesk::new(
        LocalGit::new(GitCli::new(env), state, Some(home)),
        chosen_folder,
        record_link,
    )
}

/// La aplicación sin planificador: nada cambia solo entre una orden y la siguiente.
fn app() -> App {
    let (core, folder) = seeded();
    let core = Arc::new(core);
    let session = Arc::new(Session::new(record_link));
    let backend = Arc::<Core<Fakes>>::clone(&core);
    session.serve(backend, LiveRuns::default(), RefreshRequests::default());
    let app = mock_builder()
        .manage(Arc::clone(&session))
        .manage(settings(&folder))
        .manage(Arc::new(updater(&folder)))
        .manage(Arc::new(git_desk(&folder)))
        .invoke_handler(commands::handler())
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .build()
        .unwrap();
    App {
        session,
        core,
        window,
        _running: app,
        folder,
    }
}

impl App {
    fn call(&self, command: &str, args: &Value) -> Result<Value, Value> {
        let request = InvokeRequest {
            cmd: command.to_owned(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args.clone()),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        };
        get_ipc_response(&self.window, request).map(|body| body.deserialize().unwrap())
    }

    fn code(&self, command: &str, args: &Value) -> Value {
        self.call(command, args).unwrap_err()["code"].clone()
    }
}

/// Las órdenes con éxito y con error, en el orden en que se ejecutan.
fn cases() -> Vec<(&'static str, Value)> {
    let step = json!({ "repoId": "10", "runId": "2", "jobId": "7", "step": 1 });
    vec![
        ("app_info", json!({})),
        ("get_app_status", json!({})),
        ("get_today", json!({})),
        ("list_repos", json!({})),
        ("get_ci", json!({})),
        ("get_data_status", json!({})),
        ("list_accounts", json!({})),
        ("read_step_log", step),
        (
            "connect_account",
            json!({ "owner": "example-new", "token": "example-token" }),
        ),
        ("disconnect_account", json!({ "accountId": "3" })),
        ("sync_now", json!({})),
        (
            "open_link",
            json!({ "url": "https://github.com/example-user/alpha" }),
        ),
        (
            "connect_account",
            json!({ "owner": "not an owner", "token": "example-token" }),
        ),
        ("disconnect_account", json!({ "accountId": "999" })),
        ("open_link", json!({ "url": "https://example.test/" })),
        (
            "read_step_log",
            json!({ "repoId": "999", "runId": "2", "jobId": "7", "step": 1 }),
        ),
        ("get_settings", json!({})),
        (
            "set_preference",
            json!({ "change": { "key": "theme", "value": "system" } }),
        ),
        ("reset_preferences", json!({})),
        ("set_autostart", json!({ "enabled": true, "hidden": true })),
        (
            "set_autostart",
            json!({ "enabled": false, "hidden": false }),
        ),
        ("list_fonts", json!({})),
        ("get_trends", json!({})),
        ("get_themes", json!({})),
        (
            "import_theme",
            json!({ "fileName": "roto.toml", "text": "name = \"Roto\"\nbase = \"dark\"\ncss = 1\n[colors]\ntext = \"red\"\n" }),
        ),
        ("get_pc", json!({})),
        (
            "set_preference",
            json!({ "change": { "key": "myPc", "value": true } }),
        ),
        ("get_pc", json!({})),
    ]
    .into_iter()
    .chain(item_cases())
    .chain(planning_cases())
    .collect()
}

/// Los detalles y lo que se cambia sobre un elemento.
fn item_cases() -> Vec<(&'static str, Value)> {
    vec![
        (
            "get_dependency_alert",
            json!({ "repoId": "10", "number": 1 }),
        ),
        ("get_secret_alert", json!({ "repoId": "20", "number": 2 })),
        (
            "get_secret_code",
            json!({ "repoId": "20", "number": 2, "location": 0, "expand": 0 }),
        ),
        ("get_pull_request", json!({ "repoId": "10", "number": 3 })),
        ("get_pull_request", json!({ "repoId": "999", "number": 3 })),
        ("get_workflow_file", json!({ "repoId": "10", "runId": "2" })),
        (
            "get_workflow_file",
            json!({ "repoId": "10", "runId": "2", "path": "README.md" }),
        ),
        ("get_run_history", json!({ "repoId": "10", "runId": "2" })),
        ("get_run_history", json!({ "repoId": "999", "runId": "2" })),
        ("get_branch_graph", json!({ "repoId": "10" })),
        ("get_branch_graph", json!({ "repoId": "999" })),
        (
            "get_commit",
            json!({ "repoId": "10", "sha": "a".repeat(40) }),
        ),
        ("get_commit", json!({ "repoId": "10", "sha": "../../user" })),
        ("list_pull_requests", json!({})),
        ("get_repo_overview", json!({ "repoId": "10" })),
        ("get_repo_overview", json!({ "repoId": "999" })),
        ("get_remote_powers", json!({ "repoId": "10" })),
        ("get_remote_powers", json!({ "repoId": "999" })),
        (
            "act_on_github",
            json!({ "repoId": "10", "action": { "kind": "close", "number": 7 } }),
        ),
        (
            "act_on_github",
            json!({ "repoId": "10", "action": { "kind": "comment", "number": 7, "body": "" } }),
        ),
        ("get_remote_history", json!({})),
        ("check_update", json!({ "force": false })),
        (
            "postpone_items",
            json!({ "keys": ["alert:10:1"], "how": "day" }),
        ),
        ("get_today", json!({})),
        ("restore_items", json!({ "keys": ["alert:10:1"] })),
        (
            "postpone_items",
            json!({ "keys": ["secret:20:2"], "how": "untilChange" }),
        ),
        (
            "set_labels",
            json!({ "target": { "owner": "example-user", "repo": null }, "labels": ["work"] }),
        ),
        (
            "set_exclusion",
            json!({ "target": { "owner": "example-org", "repo": "beta" }, "excluded": true }),
        ),
        ("get_settings", json!({})),
        (
            "set_exclusion",
            json!({ "target": { "owner": "example-org", "repo": "beta" }, "excluded": false }),
        ),
        (
            "set_exclusion",
            json!({ "target": { "owner": "example-org", "repo": "../x" }, "excluded": true }),
        ),
        (
            "set_preference",
            json!({ "change": { "key": "fontSize", "value": 40 } }),
        ),
    ]
}

/// El auditor, las caducidades y la limpieza. Se lee cada cosa antes de cambiarla: así el falso de la interfaz,
/// que parte de estas respuestas, contesta igual.
fn planning_cases() -> Vec<(&'static str, Value)> {
    let entry = |name: &str| {
        json!({ "entry": {
            "id": null, "name": name, "date": "1970-05-10", "purpose": "Example website",
            "renewAt": "https://example.test", "noticeDays": 30,
        } })
    };
    vec![
        ("get_audit", json!({})),
        ("run_audit", json!({})),
        (
            "set_audit_rule",
            json!({ "rule": "readme", "level": "off" }),
        ),
        ("get_calendar", json!({})),
        ("save_expiration", entry("Example domain")),
        ("save_expiration", entry("ghp_exampleexample1234")),
        ("delete_expiration", json!({ "id": 1 })),
        ("export_calendar", json!({ "path": "relative.ics" })),
        ("get_inventory", json!({})),
        ("set_repo_kept", json!({ "repo": "999", "kept": true })),
        ("set_inventory_months", json!({ "months": 12 })),
    ]
}

/// Los dos tipos de novedad de una ejecución, que viajan por un `Channel`.
fn run_updates(app: &App) -> Vec<Value> {
    let detail = block_on(
        GetRunDetail {
            ci: &app.core.github,
            secrets: &app.core.secrets,
            data: &app.core.data,
            config: &app.core.config,
            clock: &app.core.clock,
        }
        .execute(&Context::local(), RepoId(10), RunId(2)),
    )
    .unwrap();
    let insight = block_on(
        GetRunInsight {
            github: &app.core.github,
            secrets: &app.core.secrets,
            data: &app.core.data,
            config: &app.core.config,
        }
        .execute(&Context::local(), &detail),
    );
    let now = Timestamp(10_000_000);
    [
        run_update(Ok(detail), insight, false, now),
        run_update(
            Err(pluton_application::AppError::NotFound),
            RunInsight::default(),
            true,
            now,
        ),
    ]
    .iter()
    .map(|update| serde_json::to_value(update).unwrap())
    .collect()
}

#[test]
fn answers_match_the_fixtures_shared_with_the_interface() {
    let app = app();
    let updates = run_updates(&app);
    let calls: Vec<Value> = cases()
        .into_iter()
        .map(|(command, args)| {
            // El falso de GitHub solo admite el centinela como token.
            let mut sent = args.clone();
            if sent.get("token").is_some() {
                sent["token"] = json!(SENTINEL);
            }
            match app.call(command, &sent) {
                Ok(response) => {
                    json!({ "command": command, "args": args, "response": response })
                }
                Err(error) => json!({ "command": command, "args": args, "error": error }),
            }
        })
        .collect();
    let actual = json!({ "calls": calls, "runUpdates": updates });

    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        let text = serde_json::to_string_pretty(&actual).unwrap() + "\n";
        fs::write(FIXTURES, text).unwrap();
    }
    let expected: Value = serde_json::from_str(&fs::read_to_string(FIXTURES).unwrap()).unwrap();
    assert_eq!(
        actual, expected,
        "regenera con UPDATE_FIXTURES=1 cargo test -p pluton-desktop"
    );
    assert!(
        OPENED
            .lock()
            .unwrap()
            .contains(&"https://github.com/example-user/alpha".to_owned())
    );
}

/// Todo lo que la aplicación ha escrito, byte a byte.
fn on_disk(folder: &Folder) -> Vec<u8> {
    fn read(path: &Path) -> Vec<u8> {
        if path.is_dir() {
            fs::read_dir(path)
                .unwrap()
                .flat_map(|entry| read(&entry.unwrap().path()))
                .collect()
        } else {
            fs::read(path).unwrap()
        }
    }
    read(&folder.0)
}

#[test]
fn the_token_never_comes_back() {
    let app = app();
    let mut seen = String::new();
    for (command, mut args) in cases() {
        if args.get("token").is_some() {
            args["token"] = json!(format!("  {SENTINEL}\n"));
        }
        let answer = app.call(command, &args);
        write!(seen, "{answer:?}").unwrap();
    }
    // Ni siquiera cuando Tauri rechaza el argumento por su tipo, ni cuando GitHub falla.
    // Un número sí saldría en el mensaje de serde si no se tapara.
    let number = 987_654_321_012_u64;
    let args = json!({ "owner": "example-new", "token": number });
    let error = app.call("connect_account", &args).unwrap_err().to_string();
    assert!(!error.contains(&number.to_string()), "{error}");
    for token in [json!({ "value": SENTINEL }), json!([SENTINEL])] {
        let args = json!({ "owner": "example-new", "token": token });
        let error = app.call("connect_account", &args).unwrap_err();
        seen.push_str(&error.to_string());
    }
    for owner in [SENTINEL, "unknown-owner"] {
        let args = json!({ "owner": owner, "token": SENTINEL });
        let error = app.call("connect_account", &args).unwrap_err();
        seen.push_str(&error.to_string());
    }

    assert!(!seen.contains(SENTINEL), "{seen}");
    let disk = on_disk(&app.folder);
    assert!(
        !disk
            .windows(SENTINEL.len())
            .any(|w| w == SENTINEL.as_bytes())
    );
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn connecting_logs_nothing_about_the_token() {
    let app = app();
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();

    runtime.block_on(async {
        for owner in ["example-new", "unknown-owner"] {
            let token = SecretString::from(SENTINEL);
            app.session.connect(owner, token).await.ok();
        }
        tracing::info!("marker");
    });

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("marker"));
    assert!(!log.contains(SENTINEL), "{log}");
}

#[test]
fn every_input_is_validated() {
    let app = app();
    let calls = app.core.github.0.lock().unwrap().calls.len();

    for id in ["", "+1", "-1", "1 ", "abc", "99999999999999999999"] {
        assert_eq!(parse_id(id), Err(ErrorCodeDto::InvalidId), "{id}");
        let args = json!({ "accountId": id });
        assert_eq!(app.code("disconnect_account", &args), "invalidId");
    }
    assert_eq!(parse_id("18446744073709551615"), Ok(u64::MAX));

    for owner in ["", "a/b", "..", "ghp_example"] {
        let args = json!({ "owner": owner, "token": SENTINEL });
        assert_eq!(app.code("connect_account", &args), "invalidOwner");
    }
    for token in ["", "two words", &"a".repeat(256)] {
        let args = json!({ "owner": "example-new", "token": token });
        assert_eq!(app.code("connect_account", &args), "invalidToken");
    }
    // Nada de lo anterior llegó a GitHub.
    assert_eq!(app.core.github.0.lock().unwrap().calls.len(), calls);
}

#[test]
fn only_github_links_reach_the_browser() {
    let session = Session::new(record_link);
    let long = format!("https://github.com/{}", "a".repeat(3000));
    for url in [
        "http://github.com/x",
        "https://github.com.example.test/x",
        "https://user@github.com/x",
        "file:///etc/hostname",
        "--help",
        "https://github.com/a b",
        &long,
    ] {
        assert_eq!(session.open_link(url), Err(ErrorCodeDto::InvalidLink));
        assert!(!OPENED.lock().unwrap().iter().any(|opened| opened == url));
    }
    let session = Session::new(browser_fails);
    assert_eq!(
        session.open_link("https://github.com/x"),
        Err(ErrorCodeDto::OpenLinkFailed)
    );
}

#[test]
fn a_cache_that_cannot_be_opened_is_reported_instead_of_closing() {
    let session = Arc::new(Session::new(record_link));

    session.start::<Fakes>(|| Err(ErrorCodeDto::CacheInUse));

    block_on(async {
        let status = session.app_status().await;
        assert_eq!(status.startup_error, Some(ErrorCodeDto::CacheInUse));
        assert_eq!(session.sync_now().await, Err(ErrorCodeDto::CacheInUse));
        session.shutdown().await;
    });
}

fn eventually(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

#[test]
fn one_scheduler_runs_in_the_background_and_stops_cleanly() {
    let (core, folder) = seeded();
    let session = Arc::new(Session::new(record_link));
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&changes);
    session.on_change(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });

    session.start(move || Ok(core));

    // Al quedar listo, y tras la primera pasada.
    assert!(eventually(|| changes.load(Ordering::Relaxed) >= 1));
    let (sender, updates) = mpsc::channel();
    let id =
        block_on(session.watch_run("10", "2", move |update| sender.send(update).is_ok())).unwrap();
    let update = updates.recv_timeout(Duration::from_secs(5)).unwrap();
    let RunUpdateDto::Detail { detail } = update else {
        panic!("sin detalle");
    };
    assert_eq!(detail.jobs.len(), 1);
    assert_eq!(session.watch_count(), 1);
    session.unwatch_run(id);
    assert_eq!(session.watch_count(), 0);
    assert!(session.set_visible(false));

    assert!(folder.0.join("cache.db-wal").exists());
    block_on(session.shutdown());

    // Sin planificador ni núcleo: la caché se ha cerrado y ya no se admite nada.
    assert!(eventually(|| !folder.0.join("cache.db-wal").exists()));
    assert!(!session.set_visible(true));
    assert!(block_on(session.running()).is_err());
}

#[test]
fn a_window_that_is_not_seen_is_told_once_when_it_comes_back() {
    let session = Session::new(record_link);

    assert!(session.news_for_window());
    assert!(session.activity_for_window());
    assert!(!session.take_news());

    assert!(session.set_visible(false));
    assert!(!session.news_for_window());
    assert!(!session.news_for_window());
    assert!(!session.activity_for_window());

    assert!(session.set_visible(true));
    assert!(session.take_news());
    assert!(!session.take_news());
}

#[test]
fn watched_runs_are_bounded_and_released() {
    let app = app();
    block_on(async {
        let mut ids = Vec::new();
        for _ in 0..=MAX_WATCHES {
            ids.push(app.session.watch_run("10", "2", |_| true).await.unwrap());
        }
        assert_eq!(app.session.watch_count(), MAX_WATCHES);
        app.session.unwatch_run(ids[0]);
        assert_eq!(app.session.watch_count(), MAX_WATCHES);
        app.session.clear_watches();
        assert_eq!(app.session.watch_count(), 0);
    });
}

#[test]
fn keyring_failures_have_their_own_code() {
    use pluton_application::AppError;
    use pluton_application::ports::SecretError;

    assert_eq!(
        code(AppError::Secret(SecretError::Locked)),
        ErrorCodeDto::KeyringLocked
    );
    assert_eq!(
        code(AppError::Secret(SecretError::Unavailable)),
        ErrorCodeDto::KeyringUnavailable
    );
}

#[test]
fn settings_are_saved_applied_and_reported() {
    let app = app();
    let dir = app.folder.0.join(".config/pluton-control");
    let set = |key: &str, value: Value| {
        app.call(
            "set_preference",
            &json!({ "change": { "key": key, "value": value } }),
        )
        .unwrap()
    };

    let saved = set("language", json!("en"));
    assert_eq!(saved["preferences"]["language"], "en");
    assert_eq!(
        set("fontUi", json!("Example Sans"))["preferences"]["fontUi"],
        "Example Sans"
    );
    // Otra instancia, como al reiniciar.
    let again = settings(&app.folder).settings();
    assert_eq!(
        serde_json::to_value(again).unwrap()["preferences"]["language"],
        "en"
    );

    fs::write(dir.join("config.toml"), "theme = 7\n").unwrap();
    let shown = app.call("get_settings", &json!({})).unwrap();
    assert_eq!(shown["warnings"][0]["key"], "theme");
    assert_eq!(shown["warnings"][0]["line"], 1);
    assert_eq!(shown["labelsProblem"], Value::Null);
    assert_eq!(shown["configDir"], "~/.config/pluton-control");

    fs::write(dir.join("labels.toml"), "\nexlude = []\n").unwrap();
    let shown = app.call("get_settings", &json!({})).unwrap();
    assert_eq!(shown["labelsProblem"]["kind"], "unknownKey");
    assert_eq!(shown["labelsProblem"]["line"], 2);

    fs::write(dir.join("config.toml"), "theme = \n").unwrap();
    let args = json!({ "change": { "key": "theme", "value": "dark" } });
    assert_eq!(app.code("set_preference", &args), "configNotSaved");
    assert_eq!(app.code("reset_preferences", &json!({})), "configNotSaved");
}

#[test]
fn autostart_reflects_the_file() {
    let app = app();
    let entry = app
        .folder
        .0
        .join(".config/autostart/pluton-control.desktop");
    assert_eq!(
        app.call("get_settings", &json!({})).unwrap()["autostart"]["mode"],
        "off"
    );

    let on = app
        .call(
            "set_autostart",
            &json!({ "enabled": true, "hidden": false }),
        )
        .unwrap();
    assert_eq!(on["autostart"]["mode"], "window");
    assert!(fs::read_to_string(&entry).unwrap().contains(EXECUTABLE));

    // Desactivado desde fuera de la aplicación.
    fs::write(&entry, "[Desktop Entry]\nExec=x\nHidden=true\n").unwrap();
    let shown = app.call("get_settings", &json!({})).unwrap();
    assert_eq!(shown["autostart"]["mode"], "off");
}

#[test]
fn edits_by_hand_are_noticed_once() {
    let folder = Folder::new();
    let settings = settings(&folder);
    assert!(!settings.files_changed());

    settings.config.create_missing().unwrap();

    assert!(settings.files_changed());
    assert!(!settings.files_changed());
}

#[test]
fn excluding_writes_the_file_and_forgets_at_once() {
    let app = app();
    let file = app.folder.0.join(".config/pluton-control/labels.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "# lo mío\nexclude = [\"example-org\"]\n").unwrap();
    // Las reglas que lee el núcleo son las del falso.
    app.core.config.rules.lock().unwrap().excluded = vec![pluton_domain::labels::Scope::Owner(
        "example-user".to_owned(),
    )];
    app.call(
        "postpone_items",
        &json!({ "keys": ["secret:20:2"], "how": "week" }),
    )
    .unwrap();

    // Cubierto por el propietario entero: no se reescribe el patrón.
    let one = json!({ "target": { "owner": "example-org", "repo": "beta" }, "excluded": false });
    assert_eq!(app.code("set_exclusion", &one), "coveredByOwner");

    let other = json!({ "target": { "owner": "example-user", "repo": "alpha" }, "excluded": true });
    let settings = app.call("set_exclusion", &other).unwrap();
    assert_eq!(
        settings["labelRules"]["excluded"].as_array().unwrap().len(),
        2
    );
    let written = fs::read_to_string(&file).unwrap();
    assert!(written.starts_with("# lo mío\n"), "{written}");
    assert!(written.contains("example-user/alpha"), "{written}");
    // Borrado de la caché, no solo filtrado: sin reglas tampoco vuelve.
    app.core.config.rules.lock().unwrap().excluded.clear();
    let repos = app.call("list_repos", &json!({})).unwrap();
    assert!(!repos.to_string().contains("alpha"), "{repos}");

    fs::write(&file, "exclude = [\n").unwrap();
    assert_eq!(app.code("set_exclusion", &other), "config");
    assert_eq!(fs::read_to_string(&file).unwrap(), "exclude = [\n");
}

#[test]
fn what_is_postponed_is_kept_on_disk_and_forgotten_with_the_account() {
    let app = app();
    app.call(
        "postpone_items",
        &json!({ "keys": ["secret:20:2"], "how": "week" }),
    )
    .unwrap();
    let file = app.folder.0.join("state/triage.json");
    assert!(fs::read_to_string(&file).unwrap().contains("secret:20:2"));
    let today = app.call("get_today", &json!({})).unwrap();
    assert_eq!(today["postponedCount"], 1);
    assert_eq!(today["allGood"], false);

    app.call("disconnect_account", &json!({ "accountId": "2" }))
        .unwrap();

    assert!(!fs::read_to_string(&file).unwrap().contains("secret:20:2"));
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// Los nombres entre comillas o separados por comas dentro del primer corchete tras `marker`.
fn listed(source: &str, marker: &str) -> Vec<String> {
    let start = source.find(marker).unwrap() + marker.len();
    let length = source[start..].find(']').unwrap();
    source[start..start + length]
        .split(',')
        // En otro módulo se registra con su ruta.
        .map(|name| {
            let name = name.trim().trim_matches('"');
            name.rsplit("::").next().unwrap_or(name).to_owned()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

#[test]
fn every_command_is_declared_listed_and_permitted() {
    let handled = listed(include_str!("commands.rs"), "generate_handler![");
    let declared = listed(include_str!("../build.rs"), "commands(&[");
    let capability = parse(include_str!("../capabilities/main.json"));
    let mut expected = vec![
        json!("core:event:allow-listen"),
        json!("core:event:allow-unlisten"),
    ];
    expected.extend(
        handled
            .iter()
            .map(|name| json!(format!("allow-{}", name.replace('_', "-")))),
    );

    assert_eq!(handled, declared);
    assert_eq!(capability["windows"], json!(["main"]));
    assert_eq!(capability["permissions"], Value::Array(expected));
}

#[test]
fn the_webview_stays_locked_down() {
    let config = parse(include_str!("../tauri.conf.json"));
    let csp = config["app"]["security"]["csp"].as_str().unwrap();

    assert_eq!(config["app"]["withGlobalTauri"], json!(false));
    assert!(csp.starts_with("default-src 'self';"));
    assert!(!csp.contains("unsafe-"));
}

/// Un proveedor en este equipo que empieza a contestar y no acaba.
fn endless_provider() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut open = Vec::new();
        for mut stream in listener.incoming().filter_map(Result::ok) {
            let mut request = vec![0_u8; 65_536];
            io::Read::read(&mut stream, &mut request).ok();
            io::Write::write_all(
                &mut stream,
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n\
                  data: {\"choices\":[{\"delta\":{\"content\":\"old\"}}]}\n\n",
            )
            .ok();
            open.push(stream);
        }
    });
    base
}

#[test]
fn a_stopped_answer_does_not_enter_the_new_conversation() {
    use crate::assistant::AssistantBackend;

    let (core, _folder) = seeded();
    {
        let mut preferences = core.config.preferences.lock().unwrap();
        preferences.ai.enabled = true;
        preferences.ai.provider = pluton_domain::ai::AiProviderKind::OpenAiCompatible;
        preferences.ai.base_url = endless_provider();
        "example-model".clone_into(&mut preferences.ai.model);
    }
    let prepare = |follow_up| core.prepare_ai(AiSubjectDto::Overview, None, follow_up);

    block_on(async {
        // Con «Borrar» y con una pregunta que empieza de cero.
        for starting_over in [false, true] {
            let id = prepare(false).await.unwrap().id;
            let answering = Arc::new(tokio::sync::Notify::new());
            let heard = Arc::clone(&answering);
            let updates = Box::new(move |_| {
                heard.notify_one();
                true
            });
            let restart = async {
                answering.notified().await;
                if starting_over {
                    prepare(false).await.unwrap();
                } else {
                    core.reset_ai();
                }
            };
            let both = async { tokio::join!(core.send_ai(id, true, updates), restart) };

            let (sent, ()) = tokio::time::timeout(Duration::from_secs(10), both)
                .await
                .expect("the previous answer was not stopped");

            sent.unwrap();
            assert_eq!(prepare(true).await.unwrap().messages.len(), 1);
        }
    });
}

#[test]
fn a_link_of_an_excluded_owner_or_repository_is_not_opened() {
    let app = app();
    let open = |url: &str| app.call("open_link", &json!({ "url": url }));
    let exclude = |owner: &str, repo: Option<&str>| {
        let args = json!({ "target": { "owner": owner, "repo": repo }, "excluded": true });
        app.call("set_exclusion", &args).unwrap();
    };
    exclude("example-org", Some("beta"));
    exclude("hidden-org", None);

    for url in [
        "https://github.com/example-org/beta/pull/1",
        "https://github.com/Example-Org/BETA.git",
        "https://github.com/hidden-org/anything",
        "https://github.com/orgs/hidden-org/people",
    ] {
        assert_eq!(
            app.code("open_link", &json!({ "url": url })),
            "linkExcluded"
        );
        assert!(!OPENED.lock().unwrap().iter().any(|opened| opened == url));
    }
    open("https://github.com/example-org/other").unwrap();
    open("https://github.com/settings/tokens").unwrap();

    // Sin saber qué está excluido no se abre nada que sea de alguien.
    fs::write(
        app.folder.0.join(".config/pluton-control/labels.toml"),
        "exclude = [\n",
    )
    .unwrap();
    let url = "https://github.com/example-org/other";
    assert_eq!(app.code("open_link", &json!({ "url": url })), "config");
    open("https://github.com/settings/tokens").unwrap();
}

#[test]
fn the_account_of_an_excluded_owner_is_not_listed_but_can_still_be_disconnected() {
    let app = app();
    app.core
        .config
        .rules
        .lock()
        .unwrap()
        .excluded
        .push(Scope::Owner("example-org".to_owned()));

    let accounts = app.call("list_accounts", &json!({})).unwrap();

    let owners: Vec<_> = accounts["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["owner"].clone())
        .collect();
    assert_eq!(owners, ["example-user"]);
    app.call("disconnect_account", &json!({ "accountId": "2" }))
        .unwrap();
}

#[test]
fn a_second_refresh_right_away_is_reported_as_ignored() {
    let app = app();
    let first = app.call("sync_now", &json!({})).unwrap();
    let second = app.call("sync_now", &json!({})).unwrap();

    assert_eq!(first, json!({ "accepted": true, "retryAfterSecs": 0 }));
    assert_eq!(second, json!({ "accepted": false, "retryAfterSecs": 30 }));
}

#[test]
fn an_update_is_downloaded_checked_and_opened_only_when_asked() {
    let app = app();
    assert_eq!(app.code("open_update", &json!({})), "updateUnavailable");
    let name = format!(
        "pluton-control_9.0.0_{}.deb",
        if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "amd64"
        }
    );
    let sum = "bc4a71180870f7945155fbb02f4b0a2e3faa2a62d6d31b7039013055ed19869a";
    {
        let mut remote = app.core.github.0.lock().unwrap();
        remote.package = Some(Package {
            version: "9.0.0".to_owned(),
            name: name.clone(),
            size: 7,
            digest: None,
        });
        remote.sums = format!("{sum}  {name}\n");
        remote.asset = b"package".to_vec();
    }
    let args = json!({ "onProgress": "__CHANNEL__:7" });

    let state = app.call("download_update", &args).unwrap();

    let path = app.folder.0.join("updates").join(&name);
    assert_eq!(fs::read(&path).unwrap(), b"package");
    assert_eq!(state["ready"]["path"], format!("~/updates/{name}"));
    assert_eq!(state["ready"]["sha256"], sum);
    let opened = |path: &Path| {
        let path = path.to_str().unwrap();
        OPENED.lock().unwrap().iter().any(|each| each == path)
    };
    assert!(!opened(&path));
    app.call("open_update", &json!({})).unwrap();
    assert!(opened(&path));

    // Cambiado después de comprobarlo: no se abre.
    OPENED.lock().unwrap().clear();
    fs::write(&path, b"another").unwrap();
    assert_eq!(app.code("open_update", &json!({})), "updateUnverified");
    assert!(!opened(&path));
}

#[test]
fn what_is_added_to_a_run_is_asked_once_while_its_jobs_do_not_change() {
    let app = app();
    let use_case = GetRunDetail {
        ci: &app.core.github,
        secrets: &app.core.secrets,
        data: &app.core.data,
        config: &app.core.config,
        clock: &app.core.clock,
    };
    let mut detail = block_on(use_case.execute(&Context::local(), RepoId(10), RunId(2))).unwrap();
    let asked = || {
        let calls = app.core.github.0.lock().unwrap().calls.clone();
        calls.iter().filter(|c| c.starts_with("run_info")).count()
    };
    let mut insights = Insights::default();

    let first = block_on(insights.of(app.core.as_ref(), Some(&detail)));
    let again = block_on(insights.of(app.core.as_ref(), Some(&detail)));
    assert_eq!((first == again, asked()), (true, 1));

    // Sin trabajos nuevos no se pregunta; con ellos cambiados, sí.
    detail.refresh_error = Some(pluton_application::AppError::MissingToken);
    detail.jobs.clear();
    assert_eq!(
        block_on(insights.of(app.core.as_ref(), Some(&detail))),
        first
    );
    assert_eq!(asked(), 1);
    detail.refresh_error = None;
    block_on(insights.of(app.core.as_ref(), Some(&detail)));
    assert_eq!(asked(), 2);
}

/// Las órdenes de lo avanzado, sobre un repositorio aún sin commits.
fn advanced_git_commands(app: &App, id: &Value) {
    let lost = app.call("get_lost_commits", &json!({ "id": id })).unwrap();
    assert_eq!(lost["commits"], json!([]));
    for (command, args) in [
        ("get_rebase_plan", json!({ "id": id, "base": "HEAD" })),
        ("get_conflict", json!({ "id": id, "path": "../x" })),
        ("preview_merge", json!({ "id": id, "branch": "--x" })),
        (
            "compare_commits",
            json!({ "id": id, "from": "HEAD", "to": null, "spaces": true }),
        ),
    ] {
        assert_eq!(app.code(command, &args), "invalidId", "{command}");
    }
    assert_eq!(
        app.code("search_local_code", &json!({ "id": id, "text": "x" })),
        "invalidId"
    );
    let found = app
        .call("search_local_code", &json!({ "id": id, "text": "total(" }))
        .unwrap();
    assert_eq!(found["shas"], json!([]));
    assert_eq!(
        app.code("save_patch", &json!({ "id": id, "sha": "--output=x" })),
        "invalidId"
    );
    // Lo «elegido» es una carpeta, no un parche: no se aplica nada.
    let patch = app.call("apply_patch", &json!({ "id": id })).unwrap();
    assert_eq!(patch["kind"], "failed");
    let tree = app
        .call("add_worktree", &json!({ "id": id, "branch": "none" }))
        .unwrap();
    assert_eq!(tree["kind"], "failed");
    assert_eq!(
        app.code("open_worktree", &json!({ "id": id, "worktree": "00" })),
        "notFound"
    );
}

/// La revisión: nada de lo que sale lleva la credencial, y las entradas se validan.
fn review_commands(app: &App, id: &Value, folder: &Path) {
    let key = format!("ghp_{}", "a1B2".repeat(8));
    fs::write(folder.join("key.txt"), format!("{key}\n")).unwrap();
    fs::write(
        folder.join("package-lock.json"),
        r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"}}}"#,
    )
    .unwrap();
    app.call(
        "git_act",
        &json!({ "id": id, "action": { "kind": "stageAll" } }),
    )
    .unwrap();

    let review = app
        .call("review_repo", &json!({ "id": id, "scope": "all" }))
        .unwrap();
    assert_eq!(review["findings"][0]["kind"], "secret");
    assert_eq!(review["findings"][0]["severity"], "critical");
    assert_eq!(review["findings"][0]["path"], "key.txt");
    assert_eq!(review["lockfiles"][0]["packages"], 1);
    assert_eq!(review["complete"], true);
    assert!(!review.to_string().contains(&key));

    let report = app
        .call("check_dependencies", &json!({ "id": id }))
        .unwrap();
    assert_eq!(report["packages"], 1);
    assert_eq!(report["vulnerabilities"], json!([]));

    assert!(
        app.call("review_repo", &json!({ "id": id, "scope": "everything" }))
            .is_err()
    );
    for command in ["review_repo", "check_dependencies"] {
        assert_eq!(
            app.code(command, &json!({ "id": "../x", "scope": "all" })),
            "notFound",
            "{command}"
        );
    }
}

/// Lo que rodea al commit: ni rutas de fuera ni programas que no sean de la lista.
fn around_the_commit(app: &App, id: &Value) {
    let help = app.call("get_commit_help", &json!({ "id": id })).unwrap();
    assert_eq!(help, json!({ "template": null, "people": [] }));
    let images = |source: Value, path: &str| {
        let args = json!({ "id": id, "source": source, "path": path, "previous": null });
        app.call("get_local_images", &args)
    };
    let staged = json!({ "kind": "area", "area": "staged" });
    assert_eq!(
        images(staged.clone(), "a.txt").unwrap(),
        json!({ "before": { "kind": "missing" }, "after": { "kind": "other" } })
    );
    assert!(images(staged, "../a.txt").is_err());
    assert!(images(json!({ "kind": "commit", "sha": "--all" }), "a.txt").is_err());
    for (command, args, code) in [
        (
            "get_pull_preview",
            json!({ "id": id, "base": "--x" }),
            "invalidId",
        ),
        (
            "get_pull_preview",
            json!({ "id": "../x", "base": "main" }),
            "notFound",
        ),
        (
            "open_local_in",
            json!({ "id": id, "app": "sh", "path": null }),
            "openLinkFailed",
        ),
        (
            "open_local_in",
            json!({ "id": id, "app": "code", "path": "../../etc/passwd" }),
            "invalidId",
        ),
        (
            "open_local_in",
            json!({ "id": id, "app": "code", "path": "no-esta.txt" }),
            "notFound",
        ),
    ] {
        assert_eq!(app.code(command, &args), code, "{command} {args}");
    }
    assert!(app.call("list_local_apps", &json!({})).unwrap().is_array());
    // La carpeta de prueba no es un repositorio, así que se puede crear uno dentro.
    let made = app
        .call("create_local_repo", &json!({ "name": "nuevo" }))
        .unwrap();
    assert_eq!(made["kind"], "done", "{made}");
    assert_eq!(made["repo"]["name"], "nuevo");
    let again = app
        .call("create_local_repo", &json!({ "name": "nuevo" }))
        .unwrap();
    assert_eq!(again["problem"], "notPossible");
    app.call("remove_local_repo", &json!({ "id": made["repo"]["id"] }))
        .unwrap();
}

/// El recorrido de «Git local» por las órdenes: la ventana solo manda ids.
#[test]
fn the_local_git_commands_work_by_id_only() {
    let app = app();
    let code = app.folder.0.join("home/code");
    fs::create_dir_all(code.join("app")).unwrap();
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(code.join("app"))
        .status()
        .unwrap();
    assert!(init.success());
    fs::write(code.join("app/a.txt"), "one\n").unwrap();
    *CHOSEN.lock().unwrap() = Some(code.clone());

    let found = app.call("find_local_repos", &json!({})).unwrap();
    assert_eq!(found["folder"], "~/code");
    let listed = app
        .call(
            "add_local_repos",
            &json!({ "ids": [found["repos"][0]["id"]] }),
        )
        .unwrap();
    let id = listed["repos"][0]["id"].clone();
    assert_eq!(listed["repos"][0]["folder"], "~/code/app");
    assert_eq!(listed["repos"][0]["changed"], 1);

    let act = |action: Value| {
        app.call("git_act", &json!({ "id": id, "action": action }))
            .unwrap()
    };
    let staged = act(json!({ "kind": "stageAll" }));
    assert_eq!(staged["kind"], "done");
    assert_eq!(staged["state"]["staged"][0]["path"], "a.txt");
    let refused = act(json!({ "kind": "switchBranch", "name": "--force" }));
    assert_eq!(refused["problem"], "invalid");
    assert!(
        app.call(
            "git_act",
            &json!({ "id": id, "action": { "kind": "stage", "paths": ["a.txt"], "x": 1 } })
        )
        .is_err()
    );
    let state = app.call("get_git_state", &json!({ "id": id })).unwrap();
    assert_eq!(state["kind"], "done");
    let diff = app
        .call(
            "get_local_diff",
            &json!({ "id": id, "area": "staged", "path": "a.txt", "spaces": true }),
        )
        .unwrap();
    assert_eq!(diff["file"]["additions"], 1);
    let history = app
        .call(
            "get_local_history",
            &json!({ "id": id, "limit": 10, "path": null, "focused": true }),
        )
        .unwrap();
    assert_eq!(history["commits"], json!([]));
    app.call("cancel_git", &json!({ "id": id })).unwrap();
    advanced_git_commands(&app, &id);
    review_commands(&app, &id, &code.join("app"));
    around_the_commit(&app, &id);
    app.call("open_local_folder", &json!({ "id": id })).unwrap();
    assert!(
        OPENED
            .lock()
            .unwrap()
            .contains(&code.join("app").display().to_string())
    );

    let path = code.join("app").display().to_string();
    assert_eq!(
        app.code("get_git_state", &json!({ "id": path })),
        "notFound"
    );
    assert_eq!(
        app.code("add_local_repos", &json!({ "ids": [path] })),
        "notFound"
    );
    assert_eq!(
        app.code("get_blame", &json!({ "id": id, "path": "../x" })),
        "invalidId"
    );
    assert_eq!(
        app.code("get_local_commit", &json!({ "id": id, "sha": "HEAD" })),
        "invalidId"
    );
    let gone = app.call("remove_local_repo", &json!({ "id": id })).unwrap();
    assert_eq!(gone["repos"], json!([]));
    assert!(code.join("app/a.txt").exists());

    *CHOSEN.lock().unwrap() = None;
    let none = app.call("find_local_repos", &json!({})).unwrap();
    assert_eq!(none["folder"], Value::Null);
    let clone = app
        .call("clone_repo", &json!({ "repoId": "10", "ssh": true }))
        .unwrap();
    assert_eq!(clone["kind"], "noFolder");
}

#[test]
fn an_action_on_github_goes_through_its_closed_list() {
    let app = app();
    let sent = || app.core.github.0.lock().unwrap().acted.len();
    let act = |action: Value| json!({ "repoId": "10", "action": action });

    let answer = app.call(
        "act_on_github",
        &act(json!({ "kind": "comment", "number": 7, "body": "Hola" })),
    );
    assert_eq!(answer.unwrap(), json!({ "created": null }));
    assert_eq!(sent(), 1);
    let history = app.call("get_remote_history", &json!({})).unwrap();
    assert_eq!(history[0]["kind"], "comment");
    assert_eq!(history[0]["outcome"], "done");
    assert!(!history.to_string().contains("Hola"));

    // Ni acciones, ni campos, ni identificadores fuera de la lista.
    for wrong in [
        json!({ "kind": "deleteBranch", "branch": "main" }),
        json!({ "kind": "close", "number": 7, "url": "https://api.github.com/" }),
        json!({ "kind": "cancel", "runId": "../../x" }),
        json!({ "kind": "cancel", "runId": "+5" }),
    ] {
        assert!(app.call("act_on_github", &act(wrong)).is_err());
    }
    let empty = act(json!({ "kind": "comment", "number": 7, "body": " " }));
    assert_eq!(app.code("act_on_github", &empty), "remoteInvalid");
    assert_eq!(sent(), 1);
}
