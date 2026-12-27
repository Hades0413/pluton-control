//! Alta, baja, llavero y centinela del token.

use pluton_application::ports::{FetchError, SecretError};
use pluton_application::{AppError, Context};
use pluton_domain::id::AccountId;
use pluton_domain::labels::Scope;
use pluton_domain::sync::{Resource, SyncError};

use crate::fakes::{SENTINEL, World, critical, job, repo, success};

#[test]
fn connecting_stores_the_token_and_reports_what_it_can_read() {
    let world = World::new();
    world.add_owner(1, "example-user");

    let connected = world.connect("Example-User").unwrap();

    assert_eq!(connected.account.owner, "example-user");
    assert_eq!(connected.readable, [Resource::Repos, Resource::Runs]);
    assert!(world.keyring().tokens.contains_key("example-user"));
    assert_eq!(world.db().accounts.len(), 1);
}

#[test]
fn if_the_readable_data_cannot_be_checked_nothing_is_stored() {
    let world = World::new();
    world.add_owner(1, "example-user");
    let limited = FetchError::Failed(SyncError::RateLimited);
    world.remote().readable_error = Some(limited);

    assert_eq!(
        world.connect("example-user").unwrap_err(),
        AppError::Source(limited)
    );
    assert_eq!(world.keyring().tokens.len(), 0);
    assert_eq!(world.db().accounts.len(), 0);
}

#[test]
fn a_rejected_token_is_not_stored() {
    let world = World::new();

    let error = world.connect("example-user").unwrap_err();

    assert_eq!(
        error,
        AppError::Source(FetchError::Failed(SyncError::Unauthorized))
    );
    assert_eq!(world.keyring().tokens.len(), 0);
    assert_eq!(world.db().accounts.len(), 0);
}

#[test]
fn an_excluded_owner_is_not_even_identified() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-user".to_owned()));

    assert_eq!(
        world.connect("example-user").unwrap_err(),
        AppError::OwnerExcluded
    );
    assert_eq!(world.remote().calls.len(), 0);
    assert_eq!(world.keyring().tokens.len(), 0);
}

#[test]
fn a_new_account_that_cannot_be_saved_leaves_no_token_behind() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.db().fail_save_account = true;

    assert!(matches!(
        world.connect("example-user"),
        Err(AppError::Data(_))
    ));
    assert_eq!(world.keyring().tokens.len(), 0);
}

#[test]
fn disconnecting_removes_the_token_and_only_that_cache() {
    let world = World::synced();
    world.remote().runs = vec![success(1, 10), success(2, 20)];
    world.remote().alerts = vec![critical(10, 1), critical(20, 1)];
    world.remote().jobs = vec![job(1, 1)];
    world.sync().unwrap();
    world.detail(10, 1).unwrap();

    let ctx = Context::local().for_account(AccountId(1));
    world.disconnect(&ctx).unwrap();

    assert_eq!(
        world.keyring().tokens.keys().collect::<Vec<_>>(),
        ["example-org"]
    );
    let db = world.db();
    assert!(db.accounts.iter().all(|a| a.id == AccountId(2)));
    assert!(db.repos.iter().all(|r| r.account_id == AccountId(2)));
    assert!(db.alerts.iter().all(|a| a.repo_id.0 == 20));
    assert!(db.runs.iter().all(|r| r.repo_id.0 == 20));
    assert_eq!(db.jobs.len(), 0);
    assert!(db.states.keys().all(|(repo, _)| repo.0 == 20));
    assert!(db.sync.iter().all(|s| s.account_id == AccountId(2)));
    drop(db);
}

#[test]
fn disconnecting_needs_a_known_account() {
    let world = World::synced();

    assert_eq!(
        world.disconnect(&Context::local()),
        Err(AppError::AccountRequired)
    );
    assert_eq!(
        world.disconnect(&Context::local().for_account(AccountId(9))),
        Err(AppError::AccountNotFound)
    );
    assert_eq!(world.keyring().tokens.len(), 2);
}

#[test]
fn with_a_locked_keyring_nothing_is_deleted() {
    let world = World::synced();
    world.keyring().failure = Some(SecretError::Locked);

    assert_eq!(
        world.disconnect(&Context::local().for_account(AccountId(1))),
        Err(AppError::Secret(SecretError::Locked))
    );
    assert_eq!(world.db().accounts.len(), 2);
    assert_eq!(world.db().repos.len(), 2);
}

#[test]
fn accounts_stay_separate_and_a_third_one_just_works() {
    let world = World::synced();
    world.add_owner(3, "example-third");
    world
        .remote()
        .repos
        .push(repo(30, 3, "example-third", "gamma"));
    world.connect("example-third").unwrap();
    world.sync().unwrap();

    assert_eq!(world.health(&world.ctx).unwrap().len(), 3);
    let only_third = world
        .health(&Context::local().for_account(AccountId(3)))
        .unwrap();
    assert_eq!(only_third.len(), 1);
    assert_eq!(only_third[0].repo.name, "gamma");
    assert_eq!(world.today(&world.ctx).unwrap().sources.len(), 18);
}

#[test]
fn the_token_never_leaves_the_keyring() {
    let world = World::synced();
    world.remote().runs = vec![success(1, 10)];
    world.remote().jobs = vec![job(1, 1)];
    let report = world.sync().unwrap();
    let detail = world.detail(10, 1).unwrap();
    let inbox = world.today(&world.ctx).unwrap();

    world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    let failed_report = world.sync().unwrap();
    let error = world.connect("example-user").unwrap_err();
    world.keyring().failure = Some(SecretError::Locked);
    let locked = world.connect("example-user");

    // Antes de tomar el cerrojo de la base: `health` también lo necesita.
    let health = world.health(&world.ctx);
    let stored = format!("{:?}", world.db());
    let kept = format!("{:?}", world.keyring().tokens);

    let everything = format!(
        "{stored} {kept} {health:?} {report:?} {failed_report:?} {detail:?} {inbox:?} {error:?} {error} \
         {locked:?} {:?}",
        world.ctx,
    );
    assert!(!everything.contains(SENTINEL));
}
