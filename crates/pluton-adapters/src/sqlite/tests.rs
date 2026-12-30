//! Con archivos temporales y datos ficticios.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use pluton_application::ports::{
    AuditStore, DataRepository, RepoDataState, RepoFailure, RepoResource, RepoUpdate, RunActivity,
    UpdateStore,
};
use pluton_application::{Context, ProfileId, UserId};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::{Alert, AlertKind, AlertState, Severity};
use pluton_domain::audit::{AuditFacts, Contents, Protection};
use pluton_domain::ci::{Conclusion, Job, Run, RunStatus, RunnerOrigin, Step};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::id::{AccountId, DeploymentId, JobId, PullRequestId, RepoId, RunId};
use pluton_domain::link::GitHubUrl;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::{Checked, Release, UpdateRecord};
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use rusqlite::Connection;
use rusqlite_migration::Migrations;

use super::codes::Code;
use super::open::{MIGRATIONS, STEPS, is_supported, with_suffix};
use super::queries;
use super::{CacheError, SqliteRepository, cache_path};

const ACCOUNT: AccountId = AccountId(1);
/// Por encima de `i64::MAX`: los identificadores conservan sus 64 bits.
const BIG: u64 = u64::MAX - 1;
const AT: Timestamp = Timestamp(1000);

/// Carpeta propia de cada prueba, que se borra al terminar.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "pluton-cache-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn db(&self) -> PathBuf {
        self.0.join("app").join("cache.db")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn account(id: AccountId, owner: &str) -> Account {
    Account {
        id,
        owner: owner.to_owned(),
        owner_type: OwnerType::Organization,
        expires_at: Some(Timestamp(5)),
        access: AccessState::PendingApproval,
    }
}

fn repo(id: u64, account: AccountId) -> Repo {
    Repo {
        id: RepoId(id),
        account_id: account,
        owner: "example-org".to_owned(),
        name: format!("project-{id}"),
        visibility: Visibility::Internal,
        default_branch: "main".to_owned(),
        archived: true,
        fork: false,
        last_activity: Some(Timestamp(9)),
    }
}

fn link() -> GitHubUrl {
    GitHubUrl::token_settings()
}

fn alert(repo: u64, secret: bool) -> Alert {
    Alert {
        repo_id: RepoId(repo),
        number: 1,
        kind: if secret {
            AlertKind::SecretScanning {
                secret_type: "Sample token".to_owned(),
                path: Some("config/example.env".to_owned()),
                line: Some(12),
            }
        } else {
            AlertKind::Dependabot {
                severity: Severity::Critical,
                summary: "example".to_owned(),
                package: "example".to_owned(),
            }
        },
        state: AlertState::Open,
        url: link(),
        created_at: Timestamp(3),
    }
}

fn pull(repo: u64) -> PullRequest {
    PullRequest {
        id: PullRequestId(70),
        repo_id: RepoId(repo),
        number: 7,
        title: "Example change".to_owned(),
        author: "someone".to_owned(),
        draft: true,
        branch: "feature/x".to_owned(),
        sha: "abc".to_owned(),
        url: link(),
        created_at: Some(Timestamp(4)),
    }
}

fn run(id: u64, repo: u64, status: RunStatus) -> Run {
    Run {
        id: RunId(id),
        repo_id: RepoId(repo),
        workflow: "build".to_owned(),
        title: String::new(),
        branch: "main".to_owned(),
        sha: "abc".to_owned(),
        event: "push".to_owned(),
        actor: "someone".to_owned(),
        status,
        started_at: Some(Timestamp(i64::try_from(id).unwrap_or(0))),
        ended_at: None,
        url: link(),
    }
}

fn job(id: u64, run: u64) -> Job {
    Job {
        id: JobId(id),
        run_id: RunId(run),
        name: "test".to_owned(),
        origin: RunnerOrigin::SelfHosted,
        runner: Some("runner-1".to_owned()),
        status: RunStatus::InProgress,
        started_at: Some(Timestamp(1)),
        ended_at: None,
        steps: (1..=2)
            .map(|number| Step {
                number,
                name: format!("step {number}"),
                status: RunStatus::Completed(Conclusion::Success),
                started_at: None,
                ended_at: Some(Timestamp(2)),
            })
            .collect(),
    }
}

fn deployment(repo: u64) -> Deployment {
    Deployment {
        id: DeploymentId(80),
        repo_id: RepoId(repo),
        environment: "production".to_owned(),
        version: "v1".to_owned(),
        state: DeploymentState::Failure,
        created_at: Timestamp(4),
        actor: "someone".to_owned(),
        url: link(),
    }
}

/// Una cuenta con los repositorios `repos` y un dato de cada clase en cada uno.
async fn filled(store: &SqliteRepository, ctx: &Context, account_id: AccountId, repos: &[u64]) {
    store
        .save_account(ctx, &account(account_id, "example-org"))
        .await
        .unwrap();
    let list: Vec<Repo> = repos.iter().map(|&id| repo(id, account_id)).collect();
    store.replace_repos(ctx, account_id, &list).await.unwrap();
    for &id in repos {
        let updates = [
            RepoUpdate::DependabotAlerts(vec![alert(id, false)]),
            RepoUpdate::SecretAlerts(vec![alert(id, true)]),
            RepoUpdate::PullRequests(vec![pull(id)]),
            RepoUpdate::Runs(vec![run(id * 100, id, RunStatus::InProgress)]),
            RepoUpdate::Deployments(vec![deployment(id)]),
        ];
        for update in updates {
            store
                .save_repo_data(ctx, RepoId(id), update, AT)
                .await
                .unwrap();
        }
        store
            .save_jobs(ctx, RunId(id * 100), &[job(id * 1000, id * 100)], AT)
            .await
            .unwrap();
    }
    let state = SyncState {
        account_id,
        resource: Resource::Runs,
        last_ok: Some(Timestamp(8)),
        last_error: Some(SyncFailure {
            error: SyncError::RateLimited,
            at: Timestamp(9),
        }),
    };
    store.save_sync_state(ctx, state).await.unwrap();
}

/// Cuántas filas hay de cada cosa, para ver qué sobrevive.
async fn sizes(store: &SqliteRepository, ctx: &Context) -> [usize; 8] {
    let mut jobs = 0;
    for run in [100, 200, 300] {
        jobs += store.jobs(ctx, RunId(run)).await.unwrap().jobs.len();
    }
    [
        store.accounts(ctx).await.unwrap().len(),
        store.repos(ctx).await.unwrap().len(),
        store.alerts(ctx).await.unwrap().len(),
        store.pull_requests(ctx).await.unwrap().len(),
        store.runs(ctx).await.unwrap().len(),
        jobs,
        store.deployments(ctx).await.unwrap().len(),
        store.repo_data_states(ctx).await.unwrap().len(),
    ]
}

#[tokio::test]
async fn gives_back_exactly_what_was_saved_and_keeps_it_after_reopening() {
    let folder = Folder::new();
    let ctx = Context::local();
    {
        let store = SqliteRepository::open(&folder.db()).unwrap();
        filled(&store, &ctx, AccountId(BIG), &[1]).await;
    }
    let store = SqliteRepository::open(&folder.db()).unwrap();

    assert_eq!(
        store.accounts(&ctx).await.unwrap(),
        [account(AccountId(BIG), "example-org")]
    );
    assert_eq!(store.repos(&ctx).await.unwrap(), [repo(1, AccountId(BIG))]);
    assert_eq!(
        store.alerts(&ctx).await.unwrap(),
        [alert(1, false), alert(1, true)]
    );
    assert_eq!(store.pull_requests(&ctx).await.unwrap(), [pull(1)]);
    assert_eq!(
        store.runs(&ctx).await.unwrap(),
        [run(100, 1, RunStatus::InProgress)]
    );
    assert_eq!(store.deployments(&ctx).await.unwrap(), [deployment(1)]);
    // Las de un solo repositorio, sin traer las demás.
    assert_eq!(
        store.repo_runs(&ctx, RepoId(1)).await.unwrap(),
        [run(100, 1, RunStatus::InProgress)]
    );
    assert_eq!(store.repo_runs(&ctx, RepoId(2)).await.unwrap(), []);
    let jobs = store.jobs(&ctx, RunId(100)).await.unwrap();
    assert_eq!(jobs.jobs, [job(1000, 100)]);
    assert_eq!(jobs.updated_at, Some(AT));
    let states = store.sync_states(&ctx).await.unwrap();
    assert_eq!(states[0].account_id, AccountId(BIG));
    assert_eq!(states[0].last_ok, Some(Timestamp(8)));
    assert_eq!(
        states[0].last_error.map(|f| (f.error, f.at)),
        Some((SyncError::RateLimited, Timestamp(9)))
    );
}

#[tokio::test]
async fn replacing_the_list_deletes_everything_about_what_disappeared() {
    let folder = Folder::new();
    let ctx = Context::local();
    let store = SqliteRepository::open(&folder.db()).unwrap();
    filled(&store, &ctx, ACCOUNT, &[1, 2]).await;
    assert_eq!(sizes(&store, &ctx).await, [1, 2, 4, 2, 2, 2, 2, 10]);

    store
        .replace_repos(&ctx, ACCOUNT, &[repo(2, ACCOUNT)])
        .await
        .unwrap();

    assert_eq!(sizes(&store, &ctx).await, [1, 1, 2, 1, 1, 1, 1, 5]);
}

#[tokio::test]
async fn saving_the_account_or_the_list_again_keeps_the_data() {
    let folder = Folder::new();
    let ctx = Context::local();
    let store = SqliteRepository::open(&folder.db()).unwrap();
    filled(&store, &ctx, ACCOUNT, &[1]).await;

    store
        .save_account(&ctx, &account(ACCOUNT, "Example-Org"))
        .await
        .unwrap();
    store
        .update_account(&ctx, &account(ACCOUNT, "Example-Org"))
        .await
        .unwrap();
    store
        .replace_repos(&ctx, ACCOUNT, &[repo(1, ACCOUNT)])
        .await
        .unwrap();
    // El mismo listado de ejecuciones no borra sus trabajos.
    let runs = RepoUpdate::Runs(vec![run(100, 1, RunStatus::Queued)]);
    store
        .save_repo_data(&ctx, RepoId(1), runs, AT)
        .await
        .unwrap();

    assert_eq!(sizes(&store, &ctx).await, [1, 1, 2, 1, 1, 1, 1, 5]);
    assert_eq!(store.accounts(&ctx).await.unwrap()[0].owner, "Example-Org");
}

#[tokio::test]
async fn no_permission_keeps_the_data_and_its_age_and_unavailable_deletes_it() {
    let folder = Folder::new();
    let ctx = Context::local();
    let store = SqliteRepository::open(&folder.db()).unwrap();
    filled(&store, &ctx, ACCOUNT, &[1]).await;
    let later = Timestamp(2000);
    let status = async |resource| {
        let states = store.repo_data_states(&ctx).await.unwrap();
        let found = states.iter().find(|s| s.resource == resource).unwrap();
        (found.state, found.updated_at)
    };

    for resource in RepoResource::ALL {
        store
            .save_repo_data(&ctx, RepoId(1), RepoUpdate::NoPermission(resource), later)
            .await
            .unwrap();
        assert_eq!(
            status(resource).await,
            (RepoDataState::NoPermission, Some(AT))
        );
    }
    assert_eq!(sizes(&store, &ctx).await, [1, 1, 2, 1, 1, 1, 1, 5]);

    store
        .save_repo_data(
            &ctx,
            RepoId(1),
            RepoUpdate::Unavailable(RepoResource::SecretAlerts),
            later,
        )
        .await
        .unwrap();
    assert_eq!(store.alerts(&ctx).await.unwrap(), [alert(1, false)]);
    for resource in RepoResource::ALL {
        store
            .save_repo_data(&ctx, RepoId(1), RepoUpdate::Unavailable(resource), later)
            .await
            .unwrap();
        assert_eq!(
            status(resource).await,
            (RepoDataState::Unavailable, Some(later))
        );
    }
    assert_eq!(sizes(&store, &ctx).await, [1, 1, 0, 0, 0, 0, 0, 5]);
}

#[tokio::test]
async fn deleting_an_account_leaves_nothing_of_it_and_nothing_brings_it_back() {
    let folder = Folder::new();
    let ctx = Context::local();
    let store = SqliteRepository::open(&folder.db()).unwrap();
    filled(&store, &ctx, ACCOUNT, &[1]).await;
    filled(&store, &ctx, AccountId(2), &[2]).await;

    store.delete_account(&ctx, ACCOUNT).await.unwrap();

    assert_eq!(sizes(&store, &ctx).await, [1, 1, 2, 1, 1, 1, 1, 5]);
    assert_eq!(store.sync_states(&ctx).await.unwrap().len(), 1);
    // Lo que intente guardar una pasada que ya estaba en curso se ignora.
    store
        .update_account(&ctx, &account(ACCOUNT, "example-org"))
        .await
        .unwrap();
    store
        .replace_repos(&ctx, ACCOUNT, &[repo(1, ACCOUNT)])
        .await
        .unwrap();
    store
        .save_repo_data(&ctx, RepoId(1), RepoUpdate::PullRequests(vec![pull(1)]), AT)
        .await
        .unwrap();
    store
        .save_jobs(&ctx, RunId(100), &[job(1000, 100)], AT)
        .await
        .unwrap();
    let state = SyncState {
        account_id: ACCOUNT,
        resource: Resource::Repos,
        last_ok: Some(AT),
        last_error: None,
    };
    store.save_sync_state(&ctx, state).await.unwrap();

    assert_eq!(sizes(&store, &ctx).await, [1, 1, 2, 1, 1, 1, 1, 5]);
    assert_eq!(store.sync_states(&ctx).await.unwrap().len(), 1);
}

#[tokio::test]
async fn each_user_and_profile_only_sees_its_own_rows() {
    let folder = Folder::new();
    let mine = Context::local();
    let other_user = Context {
        user: UserId("other".to_owned()),
        ..mine.clone()
    };
    let other_profile = Context {
        profile: ProfileId("work".to_owned()),
        ..mine.clone()
    };
    let store = SqliteRepository::open(&folder.db()).unwrap();
    filled(&store, &mine, ACCOUNT, &[1]).await;

    for ctx in [&other_user, &other_profile] {
        assert_eq!(sizes(&store, ctx).await, [0; 8]);
        assert_eq!(store.sync_states(ctx).await.unwrap(), []);
        assert_eq!(store.run_activity(ctx).await.unwrap(), []);
        // Los mismos identificadores en otro contexto no se pisan.
        filled(&store, ctx, ACCOUNT, &[1]).await;
        store.delete_account(ctx, ACCOUNT).await.unwrap();
    }

    assert_eq!(sizes(&store, &mine).await, [1, 1, 2, 1, 1, 1, 1, 5]);
}

#[tokio::test]
async fn summarizes_which_repositories_are_running() {
    let folder = Folder::new();
    let ctx = Context::local();
    let store = SqliteRepository::open(&folder.db()).unwrap();
    filled(&store, &ctx, ACCOUNT, &[1, 2]).await;
    let finished = RepoUpdate::Runs(vec![
        run(5, 2, RunStatus::Waiting),
        run(6, 2, RunStatus::Completed(Conclusion::Failure)),
    ]);
    store
        .save_repo_data(&ctx, RepoId(2), finished, AT)
        .await
        .unwrap();

    let activity = store.run_activity(&ctx).await.unwrap();

    let summary = |repo, running, start| RunActivity {
        repo: RepoId(repo),
        running,
        latest_start: Some(Timestamp(start)),
    };
    assert_eq!(activity, [summary(1, true, 100), summary(2, false, 6)]);
}

#[test]
fn the_files_are_private_and_the_settings_are_the_expected_ones() {
    let folder = Folder::new();
    let path = folder.db();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(path.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();

    let store = SqliteRepository::open(&path).unwrap();
    let ctx = Context::local();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(filled(&store, &ctx, ACCOUNT, &[1]));

    assert_eq!(mode(path.parent().unwrap()), 0o700);
    for file in [
        path.clone(),
        with_suffix(&path, "-wal"),
        with_suffix(&path, "-shm"),
    ] {
        assert_eq!(mode(&file), 0o600, "{}", file.display());
    }
    let settings = runtime.block_on(store.read(&ctx, |db, _| {
        let text = |pragma| db.query_row(pragma, [], |row| row.get::<_, String>(0));
        let number = |pragma| db.query_row(pragma, [], |row| row.get::<_, i64>(0));
        Ok((
            text("PRAGMA journal_mode")?,
            number("PRAGMA synchronous")?,
            number("PRAGMA foreign_keys")?,
            number("PRAGMA busy_timeout")?,
        ))
    }));
    assert_eq!(settings.unwrap(), ("wal".to_owned(), 1, 1, 5000));
}

#[test]
fn does_not_follow_symbolic_links() {
    let folder = Folder::new();
    let target = folder.0.join("elsewhere");
    fs::write(&target, "do not touch").unwrap();
    let path = folder.db();
    fs::create_dir_all(path.parent().unwrap()).unwrap();

    for link_at in [path.clone(), with_suffix(&path, "-wal")] {
        symlink(&target, &link_at).unwrap();
        assert!(SqliteRepository::open(&path).is_err());
        fs::remove_file(&link_at).unwrap();
    }
    // La carpeta tampoco puede ser un enlace.
    let linked = folder.0.join("linked");
    symlink(path.parent().unwrap(), &linked).unwrap();
    assert!(SqliteRepository::open(&linked.join("cache.db")).is_err());

    assert_eq!(fs::read_to_string(&target).unwrap(), "do not touch");
}

/// Abre, comprueba que sirve y que no se ha tocado nada más de la carpeta.
fn is_recreated(break_it: impl FnOnce(&Path)) {
    let folder = Folder::new();
    let path = folder.db();
    let ctx = Context::local();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    {
        let store = SqliteRepository::open(&path).unwrap();
        runtime.block_on(filled(&store, &ctx, ACCOUNT, &[1]));
    }
    let neighbour = path.with_file_name("cache.db.backup");
    fs::write(&neighbour, "keep me").unwrap();
    break_it(&path);

    let store = SqliteRepository::open(&path).unwrap();

    assert_eq!(runtime.block_on(sizes(&store, &ctx)), [0; 8]);
    runtime.block_on(filled(&store, &ctx, ACCOUNT, &[1]));
    assert_eq!(fs::read_to_string(neighbour).unwrap(), "keep me");
}

#[test]
fn a_file_that_is_not_a_database_is_created_again() {
    is_recreated(|path| fs::write(path, vec![7_u8; 8192]).unwrap());
}

#[test]
fn a_damaged_database_is_created_again() {
    is_recreated(|path| {
        let mut bytes = fs::read(path).unwrap();
        // Se conserva la cabecera y se estropean las páginas.
        bytes[4096..].fill(0xFF);
        fs::write(path, bytes).unwrap();
    });
}

#[test]
fn damage_in_a_page_not_read_on_opening_is_found_too() {
    is_recreated(|path| {
        let mut bytes = fs::read(path).unwrap();
        // La última página: abrir solo lee la cabecera y el esquema.
        let last = bytes.len() - 4096;
        bytes[last..].fill(0xFF);
        fs::write(path, bytes).unwrap();
    });
}

#[test]
fn a_database_from_a_newer_version_is_created_again() {
    is_recreated(|path| {
        let db = Connection::open(path).unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
    });
}

#[test]
fn a_foreign_schema_is_created_again() {
    is_recreated(|path| {
        fs::remove_file(path).unwrap();
        let db = Connection::open(path).unwrap();
        db.execute_batch("CREATE TABLE account (other TEXT)")
            .unwrap();
    });
}

#[test]
fn an_unopenable_path_is_an_error_and_nothing_is_deleted() {
    let folder = Folder::new();
    let path = folder.db();
    fs::create_dir_all(&path).unwrap();

    assert!(SqliteRepository::open(&path).is_err());

    assert!(path.is_dir());
}

#[test]
fn the_migrations_are_valid_and_upgrade_an_empty_database() {
    MIGRATIONS.validate().unwrap();
    let mut db = Connection::open_in_memory().unwrap();

    MIGRATIONS.to_latest(&mut db).unwrap();
    MIGRATIONS.to_latest(&mut db).unwrap();

    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 6);
}

#[tokio::test]
async fn the_update_record_and_the_date_of_a_pull_request_survive_reopening() {
    let folder = Folder::new();
    let ctx = Context::local();
    let asked = UpdateRecord {
        attempted_at: Timestamp(5),
        checked: None,
    };
    let answered = |latest| UpdateRecord {
        attempted_at: Timestamp(9),
        checked: Some(Checked {
            at: Timestamp(8),
            latest,
        }),
    };
    let release = Release {
        version: "1.2.3".to_owned(),
        published_at: Some(Timestamp(7)),
        notes: "Example notes".to_owned(),
        notes_truncated: true,
        url: link(),
    };
    let store = SqliteRepository::open(&folder.db()).unwrap();
    assert_eq!(store.update_record(&ctx).await.unwrap(), None);
    for record in [asked, answered(None), answered(Some(release))] {
        store.save_update_record(&ctx, &record).await.unwrap();
        let reopened = SqliteRepository::open(&folder.db()).unwrap();
        assert_eq!(reopened.update_record(&ctx).await.unwrap(), Some(record));
    }
}

#[test]
fn every_query_uses_an_index() {
    let mut db = Connection::open_in_memory().unwrap();
    MIGRATIONS.to_latest(&mut db).unwrap();

    for query in queries::ALL {
        let mut statement = db.prepare(&format!("EXPLAIN QUERY PLAN {query}")).unwrap();
        let parameters = vec![0; statement.parameter_count()];
        let plan: Vec<String> = statement
            .query_map(rusqlite::params_from_iter(parameters), |row| row.get(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        // Recorrer una tabla entera se anota como `SCAN`; `json_each` es la lista del parámetro.
        let scans: Vec<&String> = plan
            .iter()
            .filter(|step| step.starts_with("SCAN"))
            .filter(|step| !step.contains("json_each") && *step != "SCAN CONSTANT ROW")
            .collect();
        assert!(scans.is_empty(), "{query}\n{plan:?}");
        if !query.starts_with("INSERT") {
            assert!(
                plan.iter().any(|step| step.starts_with("SEARCH")),
                "{query}\n{plan:?}"
            );
        }
    }
}

#[test]
fn only_versions_with_the_wal_fix_are_accepted() {
    for good in ["3.51.3", "3.54.1", "4.0.0"] {
        assert!(is_supported(good), "{good}");
    }
    for bad in ["3.51.2", "3.50.7", "3.9", "", "x.y.z"] {
        assert!(!is_supported(bad), "{bad}");
    }
}

#[test]
fn every_value_has_a_code_of_its_own() {
    fn check<T: Code + std::fmt::Debug>(expected: usize) {
        assert_eq!(T::CODES.len(), expected);
        for (value, code) in T::CODES {
            assert_eq!(value.code(), *code);
            assert_eq!(
                T::CODES.iter().filter(|(_, other)| other == code).count(),
                1
            );
        }
    }
    check::<OwnerType>(2);
    check::<AccessState>(4);
    check::<Visibility>(3);
    check::<Severity>(4);
    check::<AlertState>(3);
    check::<RunnerOrigin>(2);
    check::<RunStatus>(12);
    check::<DeploymentState>(7);
    check::<RepoResource>(5);
    check::<RepoDataState>(3);
    check::<Resource>(6);
    check::<SyncError>(8);
}

#[test]
fn the_cache_lives_in_the_data_directory() {
    let path = |data: Option<&str>, home: Option<&str>| {
        cache_path(data.map(Path::new), home.map(Path::new))
    };

    assert_eq!(
        path(Some("/data"), Some("/home/example")),
        Some(PathBuf::from("/data/pluton-control/cache.db"))
    );
    for ignored in [None, Some(""), Some("relative")] {
        assert_eq!(
            path(ignored, Some("/home/example")),
            Some(PathBuf::from(
                "/home/example/.local/share/pluton-control/cache.db"
            ))
        );
    }
    assert_eq!(path(None, None), None);
    assert_eq!(path(None, Some("relative")), None);
}

/// Cada conexión es independiente (su hilo y sus bloqueos), como las de dos procesos.
#[test]
fn opening_at_the_same_time_creates_and_migrates_once() {
    for _ in 0..20 {
        let folder = Folder::new();
        let path = folder.db();
        let barrier = std::sync::Barrier::new(8);

        let opened: Vec<bool> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        SqliteRepository::open(&path).map(|store| store.was_recreated())
                    })
                })
                .collect();
            threads
                .into_iter()
                .map(|thread| thread.join().unwrap().unwrap())
                .collect()
        });

        assert_eq!(opened, [false; 8]);
    }
}

#[test]
fn a_damaged_database_is_not_deleted_while_someone_has_it_open() {
    let folder = Folder::new();
    let path = folder.db();
    let first = SqliteRepository::open(&path).unwrap();
    let second = SqliteRepository::open(&path).unwrap();
    // Las páginas ya escritas pasan al archivo y se estropea con las dos conexiones abiertas.
    Connection::open(&path)
        .unwrap()
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    let damaged = vec![b'x'; 8192];
    fs::write(&path, &damaged).unwrap();

    assert_eq!(SqliteRepository::open(&path).err(), Some(CacheError::InUse));
    assert_eq!(fs::read(&path).unwrap(), damaged);

    drop(first);
    assert_eq!(SqliteRepository::open(&path).err(), Some(CacheError::InUse));
    drop(second);
    // Al cerrar, SQLite puede haber escrito en el archivo: se vuelve a estropear.
    fs::write(&path, &damaged).unwrap();
    let recreated = SqliteRepository::open(&path).unwrap();
    assert!(recreated.was_recreated());
    // Tras recrearla el bloqueo vuelve a ser compartido.
    assert!(!SqliteRepository::open(&path).unwrap().was_recreated());
}

/// Una caché de la versión 1 con dos repositorios: a las ejecuciones les falló algo en el instante 2000, el primero se
/// ha leído después y el segundo no; el segundo además no da permiso para los secretos.
const VERSION_1_DATA: &str = "
    INSERT INTO account VALUES ('local', 'default', 1, 'example-org', 'organization', NULL, 'granted');
    INSERT INTO repo VALUES ('local', 'default', 1, 1, 'example-org', 'repo-1', 'private', 'main', 0, NULL);
    INSERT INTO repo VALUES ('local', 'default', 2, 1, 'example-org', 'repo-2', 'private', 'main', 0, NULL);
    INSERT INTO repo_data VALUES ('local', 'default', 1, 'runs', 'synced', 3000);
    INSERT INTO repo_data VALUES ('local', 'default', 2, 'runs', 'synced', 1000);
    INSERT INTO repo_data VALUES ('local', 'default', 2, 'secret_alerts', 'no_permission', NULL);
    INSERT INTO repo_data VALUES ('local', 'default', 2, 'pull_requests', 'synced', 1000);
    INSERT INTO sync_state VALUES ('local', 'default', 1, 'runs', 500, 'network', 2000);
    INSERT INTO sync_state VALUES ('local', 'default', 1, 'pull_requests', 1000, NULL, NULL);
";

#[tokio::test]
async fn a_version_1_cache_is_upgraded_without_losing_anything() {
    let folder = Folder::new();
    let ctx = Context::local();
    fs::create_dir_all(folder.db().parent().unwrap()).unwrap();
    {
        let mut db = Connection::open(folder.db()).unwrap();
        Migrations::from_slice(&STEPS[..1])
            .to_latest(&mut db)
            .unwrap();
        db.execute_batch(VERSION_1_DATA).unwrap();
    }

    let store = SqliteRepository::open(&folder.db()).unwrap();

    assert!(!store.was_recreated());
    assert_eq!(store.accounts(&ctx).await.unwrap().len(), 1);
    assert_eq!(store.repos(&ctx).await.unwrap().len(), 2);
    // Lo ya guardado queda como propio y sin auditar.
    assert!(
        store
            .repos(&ctx)
            .await
            .unwrap()
            .iter()
            .all(|repo| !repo.fork)
    );
    assert_eq!(store.audit_facts(&ctx).await.unwrap(), []);
    assert_eq!(store.repo_data_states(&ctx).await.unwrap().len(), 4);
    assert_eq!(store.sync_states(&ctx).await.unwrap().len(), 2);
    let failure = |error, at| SyncFailure {
        error,
        at: Timestamp(at),
    };
    assert_eq!(
        store.repo_failures(&ctx).await.unwrap(),
        [
            RepoFailure {
                repo: RepoId(2),
                resource: RepoResource::Runs,
                failure: failure(SyncError::Network, 2000),
            },
            RepoFailure {
                repo: RepoId(2),
                resource: RepoResource::SecretAlerts,
                failure: failure(SyncError::Forbidden, 0),
            },
        ]
    );
}

#[tokio::test]
async fn pending_failures_are_kept_until_the_data_is_read_or_disappears() {
    let folder = Folder::new();
    let ctx = Context::local();
    let failure = SyncFailure {
        error: SyncError::Server,
        at: AT,
    };
    let keys = [
        (RepoId(1), RepoResource::Runs),
        (RepoId(1), RepoResource::SecretAlerts),
        (RepoId(2), RepoResource::Runs),
        // No está en la caché.
        (RepoId(9), RepoResource::Runs),
    ];
    {
        let store = SqliteRepository::open(&folder.db()).unwrap();
        filled(&store, &ctx, ACCOUNT, &[1, 2]).await;
        store
            .save_repo_failures(&ctx, &keys, failure)
            .await
            .unwrap();
    }
    let store = SqliteRepository::open(&folder.db()).unwrap();
    let left = async || -> Vec<(u64, RepoResource)> {
        let failures = store.repo_failures(&ctx).await.unwrap();
        failures.iter().map(|f| (f.repo.0, f.resource)).collect()
    };
    assert_eq!(left().await.len(), 3);

    let denied = RepoUpdate::NoPermission(RepoResource::Runs);
    store
        .save_repo_data(&ctx, RepoId(1), denied, AT)
        .await
        .unwrap();
    assert_eq!(left().await.len(), 3);
    let gone = RepoUpdate::Unavailable(RepoResource::Runs);
    store
        .save_repo_data(&ctx, RepoId(1), gone, AT)
        .await
        .unwrap();
    store
        .save_repo_data(&ctx, RepoId(1), RepoUpdate::SecretAlerts(Vec::new()), AT)
        .await
        .unwrap();
    assert_eq!(left().await, [(2, RepoResource::Runs)]);

    store
        .replace_repos(&ctx, ACCOUNT, &[repo(1, ACCOUNT)])
        .await
        .unwrap();
    assert_eq!(left().await, []);
    store
        .save_repo_failures(&ctx, &keys[..1], failure)
        .await
        .unwrap();
    store.delete_account(&ctx, ACCOUNT).await.unwrap();
    assert_eq!(left().await, []);
}

/// Todo lo que hay en disco de la caché: la base y su registro de escritura.
fn on_disk(path: &Path) -> Vec<u8> {
    let mut bytes = fs::read(path).unwrap();
    bytes.extend(fs::read(with_suffix(path, "-wal")).unwrap_or_default());
    bytes
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes
        .windows(text.len())
        .any(|window| window == text.as_bytes())
}

#[tokio::test]
async fn a_removed_repo_leaves_no_readable_name_on_disk() {
    let folder = Folder::new();
    let cache = SqliteRepository::open(&folder.db()).unwrap();
    let ctx = Context::local();
    cache
        .save_account(&ctx, &account(ACCOUNT, "example-org"))
        .await
        .unwrap();
    let kept = repo(1, ACCOUNT);
    let mut gone = repo(2, ACCOUNT);
    gone.name = "very-private-name".to_owned();
    cache
        .replace_repos(&ctx, ACCOUNT, &[kept.clone(), gone])
        .await
        .unwrap();
    let mut title = pull(2);
    title.title = "very-private-title".to_owned();
    cache
        .save_repo_data(&ctx, RepoId(2), RepoUpdate::PullRequests(vec![title]), AT)
        .await
        .unwrap();
    assert!(holds(&on_disk(&folder.db()), "very-private-name"));

    cache.replace_repos(&ctx, ACCOUNT, &[kept]).await.unwrap();

    // Con la caché todavía abierta, como en la aplicación en marcha.
    let left = on_disk(&folder.db());
    assert!(!holds(&left, "very-private-name"));
    assert!(!holds(&left, "very-private-title"));
}

#[tokio::test]
async fn what_the_audit_read_lives_and_dies_with_its_repository() {
    let folder = Folder::new();
    let ctx = Context::local();
    let facts = AuditFacts {
        checked_at: AT,
        contents: Contents::Empty,
        protection: Protection::Protected,
    };
    {
        let store = SqliteRepository::open(&folder.db()).unwrap();
        filled(&store, &ctx, ACCOUNT, &[1, 2]).await;
        for id in [1, 2, 9] {
            store
                .save_audit_facts(&ctx, RepoId(id), &facts)
                .await
                .unwrap();
        }
        // Un repositorio que no está en la caché no deja nada.
        assert_eq!(store.audit_facts(&ctx).await.unwrap().len(), 2);
        let mut kept = repo(1, ACCOUNT);
        kept.fork = true;
        store
            .replace_repos(&ctx, ACCOUNT, std::slice::from_ref(&kept))
            .await
            .unwrap();
    }
    let store = SqliteRepository::open(&folder.db()).unwrap();
    assert!(store.repos(&ctx).await.unwrap()[0].fork);
    assert_eq!(store.audit_facts(&ctx).await.unwrap(), [(RepoId(1), facts)]);
}

/// Una alerta de secreto guardada antes de conocer su ubicación.
const VERSION_5_SECRET: &str = "
    INSERT INTO account VALUES ('local', 'default', 1, 'example-org', 'organization', NULL, 'granted');
    INSERT INTO repo VALUES ('local', 'default', 1, 1, 'example-org', 'repo-1', 'private', 'main', 0, NULL, 0);
    INSERT INTO alert VALUES ('local', 'default', 1, 'secret', 1, NULL, 'open', 'Sample token',
        'https://github.com/settings/tokens', 3, '');
";

#[tokio::test]
async fn a_version_5_cache_keeps_its_secrets_without_a_place() {
    let folder = Folder::new();
    fs::create_dir_all(folder.db().parent().unwrap()).unwrap();
    {
        let mut db = Connection::open(folder.db()).unwrap();
        Migrations::from_slice(&STEPS[..5])
            .to_latest(&mut db)
            .unwrap();
        db.execute_batch(VERSION_5_SECRET).unwrap();
    }

    let store = SqliteRepository::open(&folder.db()).unwrap();

    assert!(!store.was_recreated());
    let alerts = store.alerts(&Context::local()).await.unwrap();
    let kinds: Vec<_> = alerts.into_iter().map(|alert| alert.kind).collect();
    assert_eq!(
        kinds,
        [AlertKind::SecretScanning {
            secret_type: "Sample token".to_owned(),
            path: None,
            line: None,
        }]
    );
}

/// Regla: para saber cómo está algo bastan la rama principal y el último commit de cada PR abierto.
#[tokio::test]
async fn deciding_runs_are_those_of_the_default_branch_and_of_open_pull_requests() {
    let folder = Folder::new();
    let store = SqliteRepository::open(&folder.db()).unwrap();
    let ctx = Context::local();
    filled(&store, &ctx, ACCOUNT, &[1, 2]).await;
    let on = |id, branch: &str, sha: &str| Run {
        branch: branch.to_owned(),
        sha: sha.to_owned(),
        ..run(id, 1, RunStatus::Queued)
    };
    let runs = vec![
        on(1, "main", "old"),
        on(2, "feature/x", "abc"),
        on(3, "feature/x", "old"),
        on(4, "other", "old"),
    ];
    let update = RepoUpdate::Runs(runs);
    store
        .save_repo_data(&ctx, RepoId(1), update, AT)
        .await
        .unwrap();

    let found = store.deciding_runs(&ctx).await.unwrap();
    let ids = found.iter().filter(|run| run.repo_id == RepoId(1));
    assert_eq!(ids.map(|run| run.id.0).collect::<Vec<_>>(), [1, 2]);
}

/// Regla: casi todas las lecturas traen lo que ya había, y entonces no se escribe ninguna fila de datos. Lo que cambia
/// o desaparece sí se nota.
#[test]
fn saving_the_same_again_writes_nothing() {
    let mut db = Connection::open_in_memory().unwrap();
    MIGRATIONS.to_latest(&mut db).unwrap();
    let owner = queries::Owner::from(&Context::local());
    db.execute_batch(
        "INSERT INTO account VALUES ('local', 'default', 1, 'example-org', 'organization', NULL, 'active')",
    )
    .unwrap();
    let repos = [repo(1, AccountId(1))];
    let save = |update: &RepoUpdate| {
        let before = db.total_changes();
        queries::save_repo_data(&db, &owner, RepoId(1), update, AT).unwrap();
        db.total_changes() - before
    };
    queries::replace_repos(&db, &owner, AccountId(1), &repos).unwrap();
    let before = db.total_changes();
    queries::replace_repos(&db, &owner, AccountId(1), &repos).unwrap();
    assert_eq!(db.total_changes(), before);

    let changed = PullRequest {
        title: "Another title".to_owned(),
        ..pull(1)
    };
    for update in [
        RepoUpdate::DependabotAlerts(vec![alert(1, false)]),
        RepoUpdate::SecretAlerts(vec![alert(1, true)]),
        RepoUpdate::PullRequests(vec![pull(1)]),
        RepoUpdate::Deployments(vec![deployment(1)]),
    ] {
        assert_eq!(save(&update), 2);
        // Solo la fecha de la lectura.
        assert_eq!(save(&update), 1);
    }
    assert_eq!(save(&RepoUpdate::PullRequests(vec![changed])), 2);
    assert_eq!(save(&RepoUpdate::PullRequests(vec![])), 2);
}
