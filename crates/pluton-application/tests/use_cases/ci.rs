//! CI: pasadas, detalle y registro de paso.

use pluton_application::ports::{FetchError, RepoResource, SecretError};
use pluton_application::{AppError, StepLog};
use pluton_domain::access::AccessState;
use pluton_domain::ci::RunStatus;
use pluton_domain::id::RepoId;
use pluton_domain::sync::{Resource, SyncError};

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

#[test]
fn a_step_log_is_delivered_and_never_stored() {
    let world = World::synced();
    let secret_line = "log-line-SENTINEL";
    world.remote().step_log = Some(Ok(secret_line.to_owned()));

    let log = world.log(10).unwrap();

    assert_eq!(log, StepLog::Available(secret_line.to_owned()));
    assert!(!format!("{log:?}").contains(secret_line));
    assert!(!format!("{:?}", world.db()).contains(secret_line));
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
