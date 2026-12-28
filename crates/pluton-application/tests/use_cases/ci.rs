//! CI: pasadas, detalle, registro de paso y despliegues.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

use pluton_application::ports::{Clock, FetchError, RepoResource, SecretError};
use pluton_application::{AppError, StepLog};
use pluton_domain::access::{AccessState, Availability};
use pluton_domain::ci::{Conclusion, RunStatus};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::id::{DeploymentId, RepoId};
use pluton_domain::link::GitHubUrl;
use pluton_domain::sync::{Resource, SyncError};
use pluton_domain::time::Timestamp;

use crate::fakes::{World, job, run, success};

fn runs_error(world: &World, account: u64) -> Option<SyncError> {
    world
        .db()
        .sync
        .iter()
        .find(|s| s.account_id.0 == account && s.resource == Resource::Runs)
        .and_then(|s| s.last_error)
        .map(|failure| failure.error)
}

#[test]
fn watching_updates_runs_newest_first_with_an_estimate() {
    let world = World::synced();
    world.remote().runs = vec![success(1, 10), run(2, 10, RunStatus::InProgress)];

    let snapshot = world.watch(None).unwrap();

    assert_eq!(snapshot.runs.len(), 2);
    assert_eq!(snapshot.runs[0].run.id.0, 2);
    assert_eq!(snapshot.runs[0].repo.name, "alpha");
    assert_eq!(snapshot.runs[0].estimate.map(|d| d.as_secs()), Some(100));
    assert_eq!(snapshot.failures.len(), 0);
    assert!(world.remote().calls.iter().all(|c| c.starts_with("Runs:")));
}

#[test]
fn a_partial_pass_does_not_hide_an_earlier_failure() {
    let world = World::synced();
    world
        .remote()
        .repos
        .push(crate::fakes::repo(11, 1, "example-user", "delta"));
    world.sync().unwrap();
    world.remote().errors.insert(
        (RepoId(10), RepoResource::Runs),
        FetchError::Failed(SyncError::Network),
    );
    world.watch(None).unwrap();
    world.advance(10);
    world.remote().calls.clear();

    world.watch(Some(&[RepoId(11)])).unwrap();

    assert_eq!(world.remote().calls, ["Runs:delta"]);
    assert_eq!(runs_error(&world, 1), Some(SyncError::Network));
}

#[test]
fn watching_leaves_pending_what_it_could_not_ask() {
    let world = World::synced();
    world
        .remote()
        .repos
        .push(crate::fakes::repo(11, 1, "example-user", "delta"));
    world.sync().unwrap();
    world.remote().errors.insert(
        (RepoId(10), RepoResource::Runs),
        FetchError::Failed(SyncError::RateLimited),
    );
    world.advance(10);
    world.watch(None).unwrap();
    world.remote().errors.clear();
    world.advance(10);

    world.watch(Some(&[RepoId(10)])).unwrap();
    assert_eq!(runs_error(&world, 1), Some(SyncError::RateLimited));

    world.watch(Some(&[RepoId(11)])).unwrap();
    assert_eq!(runs_error(&world, 1), None);
}

#[test]
fn watching_keeps_old_runs_when_a_source_fails() {
    let world = World::synced();
    world.remote().runs = vec![success(1, 10)];
    world.watch(None).unwrap();
    world.remote().errors.insert(
        (RepoId(10), RepoResource::Runs),
        FetchError::Failed(SyncError::Unauthorized),
    );

    let snapshot = world.watch(None).unwrap();

    assert_eq!(snapshot.runs.len(), 1);
    assert_eq!(runs_error(&world, 1), Some(SyncError::Unauthorized));
    assert_eq!(
        world
            .db()
            .accounts
            .iter()
            .filter(|a| a.access == AccessState::Unauthorized)
            .count(),
        1
    );
}

#[test]
fn watching_with_a_locked_keyring_tries_once() {
    let world = World::synced();
    world.keyring().failure = Some(SecretError::Locked);
    let uses = world.keyring().uses;

    let snapshot = world.watch(None).unwrap();

    assert_eq!(world.keyring().uses, uses + 1);
    assert_eq!(snapshot.keyring, Some(SecretError::Locked));
    assert_eq!(snapshot.failures.len(), 2);
    assert_eq!(world.remote().calls.len(), 0);
    assert!(!world.today(&world.ctx).unwrap().all_good);
}

#[test]
fn watching_without_a_token_reports_it() {
    let world = World::synced();
    world.keyring().tokens.clear();

    world.watch(None).unwrap();

    assert_eq!(runs_error(&world, 1), Some(SyncError::Unauthorized));
    assert_eq!(world.remote().calls.len(), 0);
}

#[test]
fn run_detail_returns_jobs_and_falls_back_to_the_cache() {
    let world = World::synced();
    world.remote().runs = vec![success(1, 10)];
    world.remote().jobs = vec![job(7, 1)];
    world.watch(None).unwrap();

    let fresh = world.detail(10, 1).unwrap();
    assert_eq!(fresh.jobs.len(), 1);
    assert_eq!(fresh.refresh_error, None);

    world.remote().jobs_error = Some(FetchError::NoPermission);
    let stale = world.detail(10, 1).unwrap();
    assert_eq!(stale.jobs, fresh.jobs);
    assert_eq!(
        stale.refresh_error,
        Some(AppError::Source(FetchError::NoPermission))
    );

    world.keyring().failure = Some(SecretError::Locked);
    assert_eq!(
        world.detail(10, 1).unwrap().refresh_error,
        Some(AppError::Secret(SecretError::Locked))
    );
    assert_eq!(world.detail(10, 9), Err(AppError::NotFound));
    assert_eq!(world.detail(20, 1), Err(AppError::NotFound));
}

fn text(log: StepLog) -> (String, bool) {
    match log {
        StepLog::Available { log, whole_job } => (log.text, whole_job),
        other => panic!("{other:?}"),
    }
}

/// Una ejecución con el trabajo 7 en el estado dado.
fn with_job(status: RunStatus) -> World {
    let world = World::synced();
    world.remote().runs = vec![run(1, 10, RunStatus::InProgress)];
    let mut tested = job(7, 1);
    tested.status = status;
    world.remote().jobs = vec![tested];
    world.watch(None).unwrap();
    world.detail(10, 1).unwrap();
    world.remote().calls.clear();
    world
}

#[test]
fn a_step_log_is_delivered_clean_and_never_stored() {
    let world = World::synced();
    let secret_line = "log-line-SENTINEL";
    world.remote().step_log = Some(Ok(format!("\u{1b}[31m{secret_line}\u{1b}[0m\r\nok\n")));

    let log = world.log(10).unwrap();

    assert!(!format!("{log:?}").contains(secret_line));
    assert!(!format!("{:?}", world.db()).contains(secret_line));
    assert_eq!(text(log), (format!("{secret_line}\nok\n"), false));
}

#[test]
fn a_step_log_is_not_there_yet_while_its_job_runs() {
    let world = with_job(RunStatus::InProgress);

    assert_eq!(world.log(10), Ok(StepLog::NotYet));
    assert_eq!(world.remote().calls, ["log:alpha"]);
}

#[test]
fn without_a_step_log_a_finished_job_gives_its_whole_log() {
    let world = with_job(RunStatus::Completed(Conclusion::Failure));

    assert_eq!(world.log(10), Ok(StepLog::Unavailable));
    world.remote().job_log = Some(Ok("whole\u{1b}[0m job".to_owned()));
    assert_eq!(text(world.log(10).unwrap()), ("whole job".to_owned(), true));
    // La ejecución es de otro repositorio: no se sirve su trabajo desde este.
    assert_eq!(world.log(20), Ok(StepLog::Unavailable));
    world.remote().job_log = Some(Err(FetchError::NoPermission));
    assert_eq!(world.log(10), Ok(StepLog::NoPermission));
}

#[test]
fn a_step_log_may_not_exist() {
    let world = World::synced();

    assert_eq!(world.log(10), Ok(StepLog::Unavailable));
    world.remote().step_log = Some(Err(FetchError::NoPermission));
    assert_eq!(world.log(10), Ok(StepLog::NoPermission));
    world.remote().step_log = Some(Err(FetchError::Failed(SyncError::Network)));
    assert_eq!(
        world.log(10),
        Err(AppError::Source(FetchError::Failed(SyncError::Network)))
    );
    assert_eq!(world.log(99), Err(AppError::NotFound));
    world.keyring().tokens.clear();
    assert_eq!(world.log(10), Err(AppError::MissingToken));
}

fn deployment(id: u64, environment: &str, state: DeploymentState) -> Deployment {
    Deployment {
        id: DeploymentId(id),
        repo_id: RepoId(10),
        environment: environment.to_owned(),
        version: format!("v{id}"),
        state,
        created_at: Timestamp(i64::try_from(id).unwrap()),
        actor: "someone".to_owned(),
        url: GitHubUrl::token_settings(),
    }
}

#[test]
fn deployments_say_the_latest_of_each_environment_and_how_old_it_is() {
    let world = World::synced();
    world.remote().deployments = vec![
        deployment(1, "production", DeploymentState::Success),
        deployment(3, "staging", DeploymentState::Failure),
        deployment(2, "production", DeploymentState::InProgress),
    ];
    let first = world.clock.now();
    world.sync().unwrap();

    let found = world.deployments(&world.ctx).unwrap();
    assert_eq!(found[1].repo.name, "alpha");
    assert_eq!(found[1].updated_at, Some(first));
    let Availability::Known(environments) = &found[1].environments else {
        panic!("{:?}", found[1].environments);
    };
    let latest: Vec<&str> = environments.iter().map(|d| d.version.as_str()).collect();
    assert_eq!(latest, ["v2", "v3"]);
    // Sin despliegues es un dato conocido y vacío.
    assert_eq!(found[0].environments, Availability::Known(Vec::new()));

    world.advance(100);
    world.remote().errors.insert(
        (RepoId(10), RepoResource::Deployments),
        FetchError::NoPermission,
    );
    world.remote().errors.insert(
        (RepoId(20), RepoResource::Deployments),
        FetchError::Unavailable,
    );
    world.sync().unwrap();
    let found = world.deployments(&world.ctx).unwrap();
    assert_eq!(found[1].environments, Availability::NoPermission);
    assert_eq!(found[1].updated_at, Some(first));
    assert_eq!(found[0].environments, Availability::Unavailable);

    world.db().states.clear();
    let found = world.deployments(&world.ctx).unwrap();
    assert_eq!(found[0].environments, Availability::NotSynced);
}

#[test]
fn a_view_is_told_why_the_data_is_old() {
    for (error, shown) in [
        (
            AppError::Secret(SecretError::Locked),
            Some(SyncError::Keyring),
        ),
        (
            AppError::Source(FetchError::Failed(SyncError::Server)),
            Some(SyncError::Server),
        ),
        (
            AppError::Source(FetchError::NoPermission),
            Some(SyncError::Forbidden),
        ),
        (
            AppError::Source(FetchError::Unavailable),
            Some(SyncError::InvalidResponse),
        ),
        (AppError::MissingToken, Some(SyncError::Unauthorized)),
        (AppError::NotFound, None),
    ] {
        assert_eq!(error.sync_error(), shown, "{error:?}");
    }
}
