//! Las órdenes completas sobre los falsos de la aplicación (también el llavero): sin red y sin llavero real.
//! Todos los datos son ficticios.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

#[path = "../../../crates/pluton-application/tests/use_cases/fakes.rs"]
#[expect(dead_code, reason = "los falsos se comparten con los casos de uso")]
mod fakes;

use std::fs;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use clap::Parser;
use fakes::{SENTINEL, World, critical, job, leaked, repo, run, success};
use pluton_adapters::SqliteRepository;
use pluton_application::ports::{DataRepository, FetchError, RepoResource, SecretError};
use pluton_application::{Context, PostponeItems, SecretString};
use pluton_cli::{
    App, Cli, Extra, Input, InputError, Streams, exit, parse_error_message, run as execute,
    run_extra,
};
use pluton_domain::access::AccessState;
use pluton_domain::ai::AiProviderKind;
use pluton_domain::alert::AlertKind;
use pluton_domain::ci::{Conclusion, RunStatus, Step};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::id::{DeploymentId, PullRequestId, RepoId};
use pluton_domain::link::GitHubUrl;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use pluton_domain::triage::Postpone;

fn step(number: u32, name: &str, running: bool) -> Step {
    Step {
        number,
        name: name.to_owned(),
        status: if running {
            RunStatus::InProgress
        } else {
            RunStatus::Completed(Conclusion::Success)
        },
        started_at: None,
        ended_at: None,
    }
}

fn deployment(id: u64, state: DeploymentState) -> Deployment {
    Deployment {
        id: DeploymentId(id),
        repo_id: RepoId(10),
        environment: "production".to_owned(),
        version: format!("v{id}"),
        state,
        created_at: Timestamp(10_000_000),
        actor: "someone".to_owned(),
        url: GitHubUrl::token_settings(),
    }
}

struct Keyboard {
    terminal: bool,
    token: Result<String, InputError>,
    yes: bool,
    asked: u32,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            terminal: true,
            token: Ok(SENTINEL.to_owned()),
            yes: false,
            asked: 0,
        }
    }
}

impl Input for Keyboard {
    fn is_terminal(&self) -> bool {
        self.terminal
    }

    fn token(&mut self, _prompt: &mut dyn Write) -> Result<SecretString, InputError> {
        self.asked += 1;
        self.token.clone().map(SecretString::from)
    }

    fn confirm(&mut self) -> bool {
        self.asked += 1;
        self.yes
    }
}

struct Shown {
    code: u8,
    out: String,
    err: String,
}

fn command(args: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("pluton").chain(args.iter().copied())).unwrap()
}

fn pluton_with<D: DataRepository>(
    world: &World,
    data: &D,
    keyboard: &mut Keyboard,
    out: &mut dyn Write,
    args: &[&str],
    interrupted: bool,
) -> (u8, String) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let state = pluton_adapters::LocalState::default();
    let app = App {
        state: &state,
        github: &world.github,
        secrets: &world.secrets,
        data,
        config: &world.config,
        clock: &world.clock,
    };
    let mut err = Vec::new();
    let code = execute(
        &app,
        &command(args),
        &runtime,
        keyboard,
        &mut Streams { out, err: &mut err },
        || async move {
            if interrupted {
                tokio::task::yield_now().await;
            } else {
                std::future::pending::<()>().await;
            }
        },
    );
    (code, String::from_utf8(err).unwrap())
}

fn typed(world: &World, keyboard: &mut Keyboard, args: &[&str]) -> Shown {
    let mut out = Vec::new();
    let (code, err) = pluton_with(world, &world.data, keyboard, &mut out, args, false);
    Shown {
        code,
        out: String::from_utf8(out).unwrap(),
        err,
    }
}

fn pluton(world: &World, args: &[&str]) -> Shown {
    typed(world, &mut Keyboard::default(), args)
}

fn json(shown: &Shown) -> serde_json::Value {
    serde_json::from_str(&shown.out).unwrap()
}

#[test]
fn today_syncs_and_says_all_good_only_with_complete_data() {
    let world = World::synced();
    world.advance(3600);

    let shown = pluton(&world, &["today"]);

    assert_eq!(shown.code, exit::OK, "{}", shown.err);
    assert_eq!(shown.out, "Hoy · datos de hace 0 s\nTodo bien.\n");
    assert!(shown.err.contains("Sincronizando"), "{}", shown.err);
}

#[test]
fn without_a_command_it_shows_today() {
    let world = World::synced();

    assert_eq!(pluton(&world, &[]).out, pluton(&world, &["today"]).out);
    assert!(
        json(&pluton(&world, &["--json"]))["allGood"]
            .as_bool()
            .unwrap()
    );
}

#[test]
fn offline_only_reads_the_cache_and_admits_old_data() {
    let world = World::synced();
    world.advance(3 * 86_400);
    world.remote().calls.clear();
    let keyring_uses = world.keyring().uses;

    for view in ["today", "repos", "ci"] {
        let shown = pluton(&world, &[view, "--offline"]);
        assert_eq!(shown.code, exit::OK, "{view}: {}", shown.err);
        assert!(shown.out.contains("hace 3 d"), "{view}: {}", shown.out);
        assert!(!shown.out.contains("Todo bien"), "{}", shown.out);
    }
    assert_eq!(world.remote().calls, [] as [String; 0]);
    assert_eq!(world.keyring().uses, keyring_uses);
}

#[test]
fn a_leaked_secret_says_where_it_is() {
    let world = World::synced();
    let secret = |number, line| {
        let mut alert = leaked(10, number);
        alert.kind = AlertKind::SecretScanning {
            secret_type: "example".to_owned(),
            path: Some("config/example.env".to_owned()),
            line,
        };
        alert
    };
    world.remote().alerts = vec![secret(1, Some(3)), secret(2, None), leaked(10, 3)];
    world.advance(3600);

    let shown = pluton(&world, &["today"]).out;

    for line in [
        "example-user/alpha #1 example en config/example.env:3\n",
        "example-user/alpha #2 example en config/example.env\n",
        "example-user/alpha #3 example\n",
    ] {
        assert!(shown.contains(line), "{line}: {shown}");
    }
}

#[test]
fn shows_what_needs_attention_in_text_and_json() {
    let world = World::synced();
    world.remote().alerts = vec![leaked(10, 1), critical(10, 2)];
    world.remote().runs = vec![
        run(1, 20, RunStatus::Completed(Conclusion::Failure)),
        run(2, 10, RunStatus::InProgress),
    ];
    world.advance(3600);

    let today = pluton(&world, &["today"]);
    assert_eq!(today.code, exit::OK, "{}", today.err);
    assert!(
        today
            .out
            .contains("• Secreto filtrado: example-user/alpha #1")
    );
    assert!(
        today
            .out
            .contains("• Alerta crítica: example-user/alpha #2")
    );
    assert!(
        today
            .out
            .contains("• CI rota: example-org/beta build (main)")
    );
    let report = json(&pluton(&world, &["today", "--json", "--offline"]));
    assert_eq!(report["items"][0]["kind"], "leakedSecret");
    assert_eq!(report["allGood"], false);
    assert_eq!(report["data"]["complete"], true);

    let repos = pluton(&world, &["repos", "--offline"]);
    assert!(
        repos.out.contains(
            "example-user/alpha (privado) · CI sin ejecuciones · Dependabot críticas: 1 · secretos 1 · PR 0 · hace 0 s"
        ),
        "{}",
        repos.out
    );
    let report = json(&pluton(&world, &["repos", "--offline", "--json"]));
    assert_eq!(report["repos"][0]["repo"]["name"], "beta");
    assert_eq!(
        report["repos"][0]["health"]["defaultBranchCi"]["value"],
        "broken"
    );

    let ci = pluton(&world, &["ci", "--offline"]);
    assert!(
        ci.out
            .contains("en marcha example-user/alpha · build (main)"),
        "{}",
        ci.out
    );
    assert!(ci.out.contains("fallida   example-org/beta"), "{}", ci.out);
    let report = json(&pluton(&world, &["ci", "--offline", "--json"]));
    assert_eq!(report["runs"].as_array().unwrap().len(), 2);
}

#[test]
fn failed_deployments_and_green_pull_requests_are_shown_in_order() {
    let world = World::synced();
    {
        let mut remote = world.remote();
        remote.deployments = vec![Deployment {
            id: DeploymentId(7),
            repo_id: RepoId(10),
            environment: "production".to_owned(),
            version: "abc".to_owned(),
            state: DeploymentState::Failure,
            created_at: Timestamp(10_000_000),
            actor: "someone".to_owned(),
            url: GitHubUrl::token_settings(),
        }];
        remote.pull_requests = vec![PullRequest {
            id: PullRequestId(3),
            repo_id: RepoId(20),
            number: 3,
            title: "bump dependency".to_owned(),
            author: "someone".to_owned(),
            draft: false,
            branch: "feature".to_owned(),
            sha: "abc".to_owned(),
            url: GitHubUrl::token_settings(),
            created_at: None,
        }];
        remote.runs = vec![success(1, 20)];
    }
    world.advance(3600);

    let shown = pluton(&world, &["today"]);

    let failed = shown
        .out
        .find("• Despliegue fallido: example-user/alpha en production (hace 1 h)")
        .unwrap();
    let green = shown
        .out
        .find("• PR en verde: example-org/beta #3 bump dependency")
        .unwrap();
    assert!(failed < green, "{}", shown.out);
}

#[test]
fn ci_keeps_the_last_run_of_each_flow_and_everything_unfinished() {
    let world = World::synced();
    world.remote().runs = vec![
        success(1, 10),
        success(2, 10),
        run(3, 10, RunStatus::Queued),
        run(4, 10, RunStatus::InProgress),
    ];
    world.advance(3600);

    let report = json(&pluton(&world, &["ci", "--json"]));

    let ids: Vec<&str> = report["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["run"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["4", "3"]);
}

#[test]
fn text_from_github_cannot_write_to_the_terminal() {
    const HOSTILE: &str = "x\u{1b}[2J\u{1b}]0;owned\u{7}\u{9b}31m\u{202e}\u{2066}\nTodo bien.\r";
    let world = World::synced();
    {
        let mut remote = world.remote();
        let mut alert = critical(10, 1);
        alert.kind = pluton_domain::alert::AlertKind::Dependabot {
            severity: pluton_domain::alert::Severity::Critical,
            summary: HOSTILE.to_owned(),
            package: "example".to_owned(),
        };
        remote.alerts = vec![alert];
        let mut broken = run(1, 20, RunStatus::Completed(Conclusion::Failure));
        broken.actor = HOSTILE.to_owned();
        broken.branch = HOSTILE.to_owned();
        broken.workflow = HOSTILE.to_owned();
        broken.event = HOSTILE.to_owned();
        remote.runs = vec![broken];
        remote.repos[1].default_branch = HOSTILE.to_owned();
        remote.repos[1].name = HOSTILE.to_owned();
    }
    world.advance(3600);
    assert_eq!(pluton(&world, &["today"]).code, exit::OK);

    for view in ["today", "repos", "ci"] {
        for format in [&[view, "--offline"][..], &[view, "--offline", "--json"]] {
            let shown = pluton(&world, format);
            for text in [&shown.out, &shown.err] {
                assert!(
                    text.chars()
                        .all(|c| c == '\n'
                            || !(c.is_control() || matches!(c, '\u{202e}' | '\u{2066}'))),
                    "{format:?}: {text:?}"
                );
            }
            assert!(!shown.out.lines().any(|line| line == "Todo bien."));
        }
    }
    let shown = pluton(&world, &["today", "--offline"]);
    assert!(shown.out.contains("#1 x Todo bien."), "{}", shown.out);
}

#[test]
fn partial_failures_are_warned_and_never_look_fine() {
    let world = World::synced();
    world.advance(3600);
    world.remote().errors.insert(
        (RepoId(10), RepoResource::SecretAlerts),
        FetchError::NoPermission,
    );
    world.remote().errors.insert(
        (RepoId(20), RepoResource::Runs),
        FetchError::Failed(SyncError::Server),
    );

    let shown = pluton(&world, &["today"]);

    assert_eq!(shown.code, exit::INCOMPLETE, "{}", shown.err);
    assert!(!shown.out.contains("Todo bien"), "{}", shown.out);
    assert!(shown.out.contains("faltan datos"), "{}", shown.out);
    assert!(
        shown.err.contains(
            "example-user: al token le falta permiso de lectura en: Secret scanning alerts."
        ),
        "{}",
        shown.err
    );
    assert!(
        shown
            .err
            .contains("example-org: no se pudo actualizar ejecuciones de CI"),
        "{}",
        shown.err
    );
}

#[test]
fn access_problems_say_what_to_do() {
    for (failure, expected) in [
        (SecretError::Locked, "desbloquéalo"),
        (SecretError::Unavailable, "No hay llavero disponible"),
    ] {
        let world = World::synced();
        world.advance(3600);
        world.keyring().failure = Some(failure);

        let shown = pluton(&world, &["today"]);

        assert_eq!(shown.code, exit::ACCESS, "{}", shown.err);
        assert!(shown.err.contains(expected), "{}", shown.err);
        assert!(!shown.out.contains("Todo bien"), "{}", shown.out);
    }

    let world = World::synced();
    world.advance(3600);
    world.remote().identity_error = Some(FetchError::Failed(SyncError::Unauthorized));
    for id in [10, 20] {
        for resource in RepoResource::ALL {
            world.remote().errors.insert(
                (RepoId(id), resource),
                FetchError::Failed(SyncError::Unauthorized),
            );
        }
    }
    let shown = pluton(&world, &["repos"]);
    assert_eq!(shown.code, exit::ACCESS, "{}", shown.err);
    assert!(
        shown.err.contains("pluton account add example-user"),
        "{}",
        shown.err
    );
}

#[test]
fn warns_about_tokens_about_to_expire_or_pending_approval() {
    let world = World::synced();
    let now = *world.clock.0.lock().unwrap();
    {
        let mut db = world.db();
        db.accounts[0].expires_at = Some(Timestamp(now + 2 * 86_400));
        db.accounts[1].access = AccessState::PendingApproval;
    }

    let shown = pluton(&world, &["today", "--offline"]);

    assert!(
        shown.err.contains("el token caduca en 2 d"),
        "{}",
        shown.err
    );
    assert!(
        shown.err.contains("pendiente de aprobación"),
        "{}",
        shown.err
    );
    assert!(shown.out.contains("• Token:"), "{}", shown.out);
}

#[test]
fn a_first_load_bigger_than_a_pass_reports_progress_and_finishes() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.remote().repos = (0..30)
        .map(|n| repo(100 + n, 1, "example-user", &format!("repo-{n:02}")))
        .collect();
    world.connect("example-user").unwrap();

    let shown = pluton(&world, &["today"]);

    assert_eq!(shown.code, exit::OK, "{}", shown.err);
    assert!(
        shown.err.contains("30 datos pedidos, quedan 120"),
        "{}",
        shown.err
    );
    assert!(
        shown.err.contains("30 datos pedidos, quedan 0"),
        "{}",
        shown.err
    );
    assert!(shown.out.contains("Todo bien."), "{}", shown.out);
}

#[test]
fn interrupting_stops_without_printing_half_data() {
    let world = World::synced();
    world.advance(3600);
    world.remote().hang = true;
    let mut out = Vec::new();

    let (code, err) = pluton_with(
        &world,
        &world.data,
        &mut Keyboard::default(),
        &mut out,
        &["today"],
        true,
    );

    assert_eq!(code, exit::INTERRUPTED);
    assert_eq!(out, [] as [u8; 0]);
    assert!(err.contains("Interrumpido"), "{err}");
    assert!(
        !pluton(&world, &["today", "--offline"])
            .err
            .contains("panic")
    );
}

struct Closed(io::ErrorKind);

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(self.0.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_closed_pipe_is_not_a_failure_but_a_full_disk_is() {
    let world = World::synced();
    let write_to = |kind| {
        pluton_with(
            &world,
            &world.data,
            &mut Keyboard::default(),
            &mut Closed(kind),
            &["repos", "--offline"],
            false,
        )
        .0
    };

    assert_eq!(write_to(io::ErrorKind::BrokenPipe), exit::OK);
    assert_eq!(write_to(io::ErrorKind::StorageFull), exit::FAILURE);
}

#[test]
fn accounts_are_added_listed_and_removed() {
    let world = World::new();
    world.add_owner(1, "example-user");

    let empty = pluton(&world, &["account", "list"]);
    assert_eq!((empty.code, empty.out.as_str()), (exit::OK, ""));
    assert!(empty.err.contains("account add"), "{}", empty.err);

    let added = pluton(&world, &["account", "add", "example-user"]);
    assert_eq!(added.code, exit::OK, "{}", added.err);
    assert!(
        added
            .out
            .starts_with("Cuenta conectada: example-user · usuario · acceso correcto")
    );
    // El falso solo deja leer repositorios y ejecuciones.
    assert!(
        added.err.contains("Secret scanning alerts"),
        "{}",
        added.err
    );
    assert!(world.keyring().tokens.contains_key("example-user"));

    let listed = json(&pluton(&world, &["account", "list", "--json"]));
    assert_eq!(listed["accounts"][0]["owner"], "example-user");

    let mut keyboard = Keyboard::default();
    let kept = typed(
        &world,
        &mut keyboard,
        &["account", "remove", "Example-User"],
    );
    assert_eq!((kept.code, keyboard.asked), (exit::FAILURE, 1));
    assert!(
        kept.err.contains("¿Desconectar example-user?"),
        "{}",
        kept.err
    );
    assert_eq!(world.db().accounts.len(), 1);

    let mut piped = Keyboard {
        terminal: false,
        yes: true,
        ..Keyboard::default()
    };
    let refused = typed(&world, &mut piped, &["account", "remove", "example-user"]);
    assert_eq!((refused.code, piped.asked), (exit::USAGE, 0));
    assert_eq!(world.db().accounts.len(), 1);

    let removed = typed(
        &world,
        &mut piped,
        &["account", "remove", "example-user", "--yes", "--json"],
    );
    assert_eq!(removed.code, exit::OK, "{}", removed.err);
    assert_eq!(json(&removed)["owner"], "example-user");
    assert_eq!(world.db().accounts.len(), 0);
    assert!(world.keyring().tokens.is_empty());
    assert_eq!(
        pluton(&world, &["account", "remove", "example-user", "--yes"]).code,
        exit::FAILURE
    );
}

#[test]
fn the_account_of_an_excluded_owner_is_not_listed_but_can_be_removed() {
    let world = World::new();
    world.add_owner(1, "example-user");
    pluton(&world, &["account", "add", "example-user"]);
    world
        .rules()
        .excluded
        .push(pluton_domain::labels::Scope::Owner(
            "example-user".to_owned(),
        ));

    let listed = json(&pluton(&world, &["account", "list", "--json"]));
    assert_eq!(listed["accounts"].as_array().unwrap().len(), 0);
    let removed = pluton(&world, &["account", "remove", "example-user", "--yes"]);
    assert_eq!(removed.code, exit::OK, "{}", removed.err);
    assert_eq!(world.db().accounts.len(), 0);
}

#[test]
fn a_bad_owner_is_rejected_without_repeating_it_or_asking_for_a_token() {
    let world = World::new();
    let secret = format!("ghp_{SENTINEL}");
    for owner in [secret.as_str(), "two words", "a/b"] {
        let mut keyboard = Keyboard::default();

        let shown = typed(&world, &mut keyboard, &["account", "add", owner]);

        assert_eq!((shown.code, keyboard.asked), (exit::USAGE, 0));
        assert!(!shown.err.contains(owner) && !shown.err.contains(SENTINEL));
    }
    let mut keyboard = Keyboard::default();
    let offline = typed(&world, &mut keyboard, &["account", "add", "a", "--offline"]);
    assert_eq!((offline.code, keyboard.asked), (exit::USAGE, 0));
}

#[test]
fn a_token_that_cannot_be_read_stores_nothing() {
    for (error, code) in [
        (InputError::Cancelled, exit::INTERRUPTED),
        (InputError::Empty, exit::USAGE),
        (InputError::Invalid, exit::USAGE),
        (InputError::Unreadable, exit::FAILURE),
    ] {
        let world = World::new();
        let mut keyboard = Keyboard {
            token: Err(error),
            ..Keyboard::default()
        };

        let shown = typed(&world, &mut keyboard, &["account", "add", "example-user"]);

        assert_eq!(shown.code, code, "{error:?}");
        assert!(world.keyring().tokens.is_empty() && world.remote().calls.is_empty());
    }
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Alta, sincronización y errores con un token centinela y la caché real en un directorio temporal.
#[test]
fn the_token_never_leaves_the_keyring() {
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("sentinel-{}", std::process::id()));
    let data = SqliteRepository::open(&folder.join("cache.db")).unwrap();
    let mut shown = String::new();
    let failures = [
        None,
        Some(FetchError::NoPermission),
        Some(FetchError::Unavailable),
        Some(FetchError::Failed(SyncError::Unauthorized)),
        Some(FetchError::Failed(SyncError::Network)),
        Some(FetchError::Failed(SyncError::Slow)),
        Some(FetchError::Failed(SyncError::RateLimited)),
        Some(FetchError::Failed(SyncError::Server)),
    ];
    let world = World::new();
    world.add_owner(1, "example-user");
    world.remote().repos = vec![repo(10, 1, "example-user", "alpha")];
    for failure in failures.into_iter().chain([None]) {
        world.remote().identity_error = failure;
        for args in [
            &["account", "add", "example-user", "--json"][..],
            &["today", "--json"],
            &["repos"],
        ] {
            let mut out = Vec::new();
            let (_, err) = pluton_with(
                &world,
                &data,
                &mut Keyboard::default(),
                &mut out,
                args,
                false,
            );
            shown.push_str(&String::from_utf8(out).unwrap());
            shown.push_str(&err);
        }
        world.advance(3600);
    }
    for failure in [SecretError::Locked, SecretError::Unavailable] {
        world.keyring().failure = Some(failure);
        let mut out = Vec::new();
        let (code, err) = pluton_with(
            &world,
            &data,
            &mut Keyboard::default(),
            &mut out,
            &["account", "add", "example-user"],
            false,
        );
        assert_eq!(code, exit::ACCESS, "{err}");
        shown.push_str(&err);
    }
    world.keyring().failure = None;
    let ctx = Context::local();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    assert_eq!(runtime.block_on(data.accounts(&ctx)).unwrap().len(), 1);
    drop(data);

    assert!(shown.contains("example-user"), "the commands did run");
    assert!(!shown.contains("SENTINEL"), "{shown}");
    assert!(!String::from_utf8_lossy(&logs.0.lock().unwrap()).contains("SENTINEL"));
    for entry in fs::read_dir(&folder).unwrap() {
        let bytes = fs::read(entry.unwrap().path()).unwrap();
        assert!(!bytes.windows(8).any(|window| window == b"SENTINEL"));
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn parse_errors_that_could_repeat_a_token_use_a_fixed_message() {
    let args = |list: &[&str]| list.iter().map(|&a| a.to_owned()).collect::<Vec<_>>();
    let secret = format!("github_pat_{SENTINEL}");

    for list in [
        &["account", "add", "example-user", "plain-secret"][..],
        &["account", "add", "example-user", &secret],
        &["--token", &secret],
    ] {
        let message = parse_error_message(&args(list)).unwrap();
        assert!(!message.contains("SENTINEL") && !message.contains("plain-secret"));
    }
    assert!(parse_error_message(&args(&["todya"])).is_none());
}

#[test]
fn ci_shows_where_a_running_run_goes_and_the_latest_deployments() {
    let world = World::synced();
    world.remote().runs = vec![run(1, 10, RunStatus::InProgress), success(2, 20)];
    let mut tested = job(7, 1);
    tested.runner = Some("builder".to_owned());
    tested.steps = vec![step(1, "setup", false), step(2, "compile", true)];
    world.remote().jobs = vec![tested];
    world.remote().deployments = vec![deployment(1, DeploymentState::Success)];
    world.remote().errors.insert(
        (RepoId(20), RepoResource::Deployments),
        FetchError::NoPermission,
    );
    world.sync().unwrap();
    world.advance(3600);
    world.remote().calls.clear();

    let shown = pluton(&world, &["ci"]);

    assert!(
        shown
            .out
            .contains("test en ejecutor propio (builder) · paso 2/2: compile"),
        "{}",
        shown.out
    );
    assert!(shown.out.contains("lleva demasiado"), "{}", shown.out);
    assert!(shown.out.contains("(main) abc"), "{}", shown.out);
    assert!(
        shown
            .out
            .contains("example-user/alpha · production: v1 correcto"),
        "{}",
        shown.out
    );
    assert!(
        shown.out.contains("example-org/beta: sin permiso"),
        "{}",
        shown.out
    );
    assert_eq!(shown.code, exit::INCOMPLETE);
    // Solo los trabajos de lo que está en marcha.
    let calls = world.remote().calls.clone();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.starts_with("jobs:"))
            .count(),
        1,
        "{calls:?}"
    );

    world.remote().calls.clear();
    let report = json(&pluton(&world, &["ci", "--offline", "--json"]));
    assert_eq!(world.remote().calls.len(), 0);
    assert_eq!(report["runs"][1]["jobs"][0]["currentStep"], 2);
    assert_eq!(report["runs"][1]["run"]["longRunning"], true);
    assert_eq!(
        report["deployments"][0]["environments"]["state"],
        "noPermission"
    );
}

#[test]
fn ci_warns_when_the_jobs_cannot_be_read_and_asks_no_more() {
    let world = World::synced();
    world.remote().runs = vec![
        run(1, 10, RunStatus::InProgress),
        run(2, 20, RunStatus::InProgress),
    ];
    world.remote().jobs_error = Some(FetchError::Failed(SyncError::Network));
    world.sync().unwrap();
    world.remote().calls.clear();

    let shown = pluton(&world, &["ci"]);

    assert!(
        shown.err.contains("No se pudieron actualizar los trabajos"),
        "{}",
        shown.err
    );
    let calls = world.remote().calls.clone();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.starts_with("jobs:"))
            .count(),
        1,
        "{calls:?}"
    );
}

/// Como si la aplicación lo hubiera pospuesto: la CLI lo respeta, lo cuenta y lo enseña si se pide.
#[test]
fn respects_what_was_postponed_and_can_include_it() {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1), critical(10, 2)];
    world.advance(3600);
    pluton(&world, &["today"]);
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("postponed-{}", std::process::id()));
    let state = pluton_adapters::LocalState::new(Some(folder.clone()));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let ctx = Context::local();
    let postpone = PostponeItems {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        triage: &state,
    };
    let keys = vec!["alert:10:1".to_owned()];
    runtime
        .block_on(postpone.execute(&ctx, &keys, Postpone::Week))
        .unwrap();
    let show = |args: &[&str]| {
        let app = App {
            state: &state,
            github: &world.github,
            secrets: &world.secrets,
            data: &world.data,
            config: &world.config,
            clock: &world.clock,
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        execute(
            &app,
            &command(args),
            &runtime,
            &mut Keyboard::default(),
            &mut Streams {
                out: &mut out,
                err: &mut err,
            },
            std::future::pending::<()>,
        );
        String::from_utf8(out).unwrap()
    };

    let shown = show(&["today", "--offline"]);
    assert_eq!(shown.matches("Alerta crítica").count(), 1, "{shown}");
    assert!(shown.contains("Pospuestos u ocultos: 1 "), "{shown}");
    let all = show(&["today", "--offline", "--all"]);
    assert_eq!(all.matches("Alerta crítica").count(), 2, "{all}");
    assert!(all.contains("vuelve en"), "{all}");
    let listed = show(&["today", "--offline", "--json"]);
    let report: serde_json::Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(report["postponedCount"], 1);
    assert_eq!(report["postponed"], serde_json::json!([]));
    fs::remove_dir_all(folder).unwrap();
}

/// `pluton ai …` con el asistente encendido hacia un puerto de este equipo en el que no escucha nadie.
fn assistant(world: &World, state: &pluton_adapters::LocalState, args: &[&str]) -> (u8, String) {
    {
        let mut preferences = world.config.preferences.lock().unwrap();
        preferences.ai.enabled = true;
        preferences.ai.provider = AiProviderKind::OpenAiCompatible;
        "http://127.0.0.1:1/v1".clone_into(&mut preferences.ai.base_url);
        "example-model".clone_into(&mut preferences.ai.model);
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let app = App {
        state,
        github: &world.github,
        secrets: &world.secrets,
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
    };
    let extra = Extra {
        ai: &pluton_adapters::AiHttp::default(),
        files: &pluton_adapters::LocalNoteFiles::default(),
        device: &pluton_adapters::DeviceFlow::default(),
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut keyboard = Keyboard {
        terminal: false,
        ..Keyboard::default()
    };
    let code = run_extra(
        &app,
        &extra,
        &command(args),
        &runtime,
        &mut keyboard,
        &mut Streams {
            out: &mut out,
            err: &mut err,
        },
        std::future::pending::<()>,
    );
    (code, String::from_utf8(err).unwrap())
}

fn state_dir(name: &str) -> pluton_adapters::LocalState {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("ai-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    pluton_adapters::LocalState::new(Some(dir))
}

#[test]
fn yes_alone_does_not_skip_the_preview_of_a_new_destination() {
    let world = World::synced();
    let state = state_dir("yes");

    let (code, err) = assistant(&world, &state, &["ai", "ask", "--yes"]);
    assert_eq!(code, exit::USAGE, "{err}");
    assert!(err.contains("No se ha enviado nada"), "{err}");

    // Ya vista: ahora sí intenta enviarlo, y no hay nadie al otro lado.
    let (code, err) = assistant(&world, &state, &["ai", "ask", "--yes"]);
    assert_eq!(code, exit::FAILURE, "{err}");
    assert!(err.contains("No se pudo hablar con el proveedor"), "{err}");
}

#[test]
fn offline_rejects_what_needs_the_provider() {
    let world = World::synced();
    let state = state_dir("offline");

    for args in [
        &["--offline", "ai", "models"][..],
        &["--offline", "ai", "ask", "--yes"],
    ] {
        let (code, err) = assistant(&world, &state, args);
        assert_eq!(code, exit::USAGE, "{args:?} {err}");
        assert!(err.contains("--offline"), "{err}");
    }
    let (code, err) = assistant(&world, &state, &["--offline", "ai", "ask", "--preview"]);
    assert_eq!(code, exit::OK, "{err}");
}
