//! Sincronización: exclusiones, estados de acceso, fallos y llavero.

use pluton_application::ports::{FetchError, RepoResource, SecretError};
use pluton_application::{AppError, Context, SourceFailure};
use pluton_domain::access::{AccessState, Availability};
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::labels::{Label, Scope};
use pluton_domain::repo::{AlertCounts, CiStatus};
use pluton_domain::status::IconColor;
use pluton_domain::sync::{Resource, SyncError};
use pluton_domain::time::Timestamp;

use crate::fakes::{World, critical, leaked, repo, success};

fn account_access(world: &World, id: u64) -> Option<AccessState> {
    world
        .db()
        .accounts
        .iter()
        .find(|account| account.id == AccountId(id))
        .map(|account| account.access)
}

#[test]
fn a_clean_sync_means_all_good() {
    let world = World::synced();

    let inbox = world.today(&world.ctx).unwrap();

    assert_eq!(inbox.items.len(), 0);
    assert!(inbox.all_good);
    assert_eq!(inbox.icon, IconColor::Green);
}

#[test]
fn an_account_that_never_synced_is_not_all_good() {
    let world = World::new();
    assert!(!world.today(&world.ctx).unwrap().all_good);

    world.add_owner(1, "example-user");
    world.connect("example-user").unwrap();

    let inbox = world.today(&world.ctx).unwrap();
    assert!(!inbox.all_good);
    assert_eq!(inbox.icon, IconColor::Yellow);
}

#[test]
fn an_excluded_repo_is_neither_queried_nor_stored() {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1)];
    world.sync().unwrap();
    assert_eq!(world.db().alerts.len(), 1);
    world.remote().calls.clear();

    world.rules().excluded.push(Scope::Repo {
        owner: "example-user".to_owned(),
        name: "alpha".to_owned(),
    });
    assert_eq!(world.today(&world.ctx).unwrap().items.len(), 0);
    assert_eq!(world.health(&world.ctx).unwrap().len(), 1);
    world.sync().unwrap();
    world.watch(None).unwrap();

    assert!(!world.remote().calls.iter().any(|c| c.ends_with(":alpha")));
    let db = world.db();
    assert!(db.repos.iter().all(|r| r.name != "alpha"));
    assert_eq!(db.alerts.len(), 0);
    assert!(db.states.keys().all(|(repo, _)| repo.0 != 10));
    drop(db);
}

#[test]
fn an_excluded_owner_is_not_queried_and_its_cache_is_dropped() {
    let world = World::synced();
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-org".to_owned()));
    let uses = world.keyring().uses;

    world.sync().unwrap();

    assert!(!world.remote().calls.iter().any(|c| c.contains("org")));
    assert_eq!(world.keyring().uses, uses + 1);
    assert!(world.db().repos.iter().all(|r| r.owner != "example-org"));
    assert_eq!(world.today(&world.ctx).unwrap().sources.len(), 6);
}

#[test]
fn with_unreadable_rules_nothing_is_queried() {
    let world = World::synced();
    *world.config.broken.lock().unwrap() = true;

    assert!(matches!(world.sync(), Err(AppError::Config(_))));
    assert!(matches!(world.watch(None), Err(AppError::Config(_))));
    assert!(matches!(world.today(&world.ctx), Err(AppError::Config(_))));
    assert_eq!(world.remote().calls.len(), 0);
}

#[test]
fn no_permission_unavailable_and_zero_are_different() {
    let world = World::synced();
    world.remote().errors.insert(
        (RepoId(10), RepoResource::SecretAlerts),
        FetchError::NoPermission,
    );
    world.remote().errors.insert(
        (RepoId(10), RepoResource::DependabotAlerts),
        FetchError::Unavailable,
    );
    let report = world.sync().unwrap();

    let health = world.health(&world.ctx).unwrap();
    let alpha = &health
        .iter()
        .find(|o| o.repo.name == "alpha")
        .unwrap()
        .health;
    let beta = &health
        .iter()
        .find(|o| o.repo.name == "beta")
        .unwrap()
        .health;
    assert_eq!(alpha.secrets, Availability::NoPermission);
    assert_eq!(alpha.dependabot, Availability::Unavailable);
    assert_eq!(beta.secrets, Availability::Known(0));
    assert_eq!(beta.dependabot, Availability::Known(AlertCounts::default()));
    // Solo «sin permiso» cuenta como fallo.
    assert_eq!(
        report.failures,
        [SourceFailure {
            account_id: AccountId(1),
            resource: Resource::SecretAlerts,
            error: SyncError::Forbidden,
        }]
    );
    assert!(!world.today(&world.ctx).unwrap().all_good);
}

#[test]
fn health_counts_what_is_cached_and_shows_labels() {
    let world = World::synced();
    world
        .rules()
        .labels
        .push((Scope::Owner("example-org".to_owned()), Label::Work));
    world.remote().alerts = vec![critical(20, 1), leaked(20, 2), leaked(20, 3)];
    world.remote().runs = vec![success(1, 20)];
    world.sync().unwrap();

    let health = world.health(&world.ctx).unwrap();

    assert_eq!(health[0].repo.owner, "example-org");
    assert_eq!(health[0].labels, [Label::Work]);
    let beta = &health[0].health;
    assert_eq!(beta.secrets, Availability::Known(2));
    assert_eq!(beta.dependabot.map(|c| c.critical), Availability::Known(1));
    assert_eq!(beta.open_pull_requests, Availability::Known(0));
    assert_eq!(
        beta.default_branch_ci,
        Availability::Known(CiStatus::Passing)
    );
    assert_eq!(
        health[1].health.default_branch_ci,
        Availability::Known(CiStatus::NoRuns)
    );
}

#[test]
fn a_repo_that_never_synced_says_so() {
    let world = World::synced();
    let extra = repo(11, 1, "example-user", "delta");
    world.db().repos.push(extra);

    let health = world.health(&world.ctx).unwrap();
    let delta = health.iter().find(|o| o.repo.name == "delta").unwrap();

    assert_eq!(delta.health.secrets, Availability::NotSynced);
    assert_eq!(delta.health.default_branch_ci, Availability::NotSynced);
}

#[test]
fn a_failing_source_keeps_old_data_and_is_not_all_good() {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1)];
    world.sync().unwrap();
    let first_ok = Timestamp(10_000_000);
    world.advance(60);
    world.remote().alerts.clear();
    world.remote().errors.insert(
        (RepoId(10), RepoResource::DependabotAlerts),
        FetchError::Failed(SyncError::Server),
    );

    world.sync().unwrap();

    assert_eq!(world.db().alerts.len(), 1);
    let inbox = world.today(&world.ctx).unwrap();
    assert_eq!(inbox.items.len(), 1);
    assert!(!inbox.all_good);
    let source = inbox
        .sources
        .iter()
        .find(|s| s.account_id == AccountId(1) && s.resource == Resource::DependabotAlerts)
        .unwrap();
    assert_eq!(source.last_ok, Some(first_ok));
    assert_eq!(source.last_error.unwrap().error, SyncError::Server);
}

#[test]
fn a_failure_listing_repos_or_identifying_keeps_the_whole_cache() {
    for fail_identity in [true, false] {
        let world = World::synced();
        let error = Some(FetchError::Failed(SyncError::Network));
        if fail_identity {
            world.remote().identity_error = error;
        } else {
            world.remote().repos_error = error;
        }

        let report = world.sync().unwrap();

        assert_eq!(report.failures.len(), 12);
        assert_eq!(world.db().repos.len(), 2);
        assert!(!world.today(&world.ctx).unwrap().all_good);
    }
}

#[test]
fn an_owner_name_that_now_belongs_to_another_account_is_not_synced() {
    let world = World::synced();
    for identity in world.remote().identities.values_mut() {
        identity.id = AccountId(identity.id.0 + 100);
    }
    world.remote().calls.clear();
    world.remote().repos.clear();
    let accounts = world.db().accounts.clone();

    let report = world.sync().unwrap();

    assert_eq!(report.failures.len(), 12);
    assert!(
        report
            .failures
            .iter()
            .all(|f| f.error == SyncError::Forbidden)
    );
    let calls = world.remote().calls.clone();
    assert!(
        calls.iter().all(|c| c.starts_with("identify:")),
        "{calls:?}"
    );
    assert_eq!(world.db().repos.len(), 2);
    assert_eq!(world.db().accounts, accounts);
    assert!(!world.today(&world.ctx).unwrap().all_good);
}

#[test]
fn rate_limit_and_rejected_token_stop_asking() {
    for error in [SyncError::RateLimited, SyncError::Unauthorized] {
        let world = World::synced();
        world.remote().errors.insert(
            (RepoId(10), RepoResource::DependabotAlerts),
            FetchError::Failed(error),
        );

        let report = world.sync().unwrap();

        let alpha = world
            .remote()
            .calls
            .iter()
            .filter(|c| c.ends_with(":alpha"))
            .count();
        assert_eq!(alpha, 1);
        assert_eq!(report.failures.len(), 5);
        let expected = if error == SyncError::Unauthorized {
            AccessState::Unauthorized
        } else {
            AccessState::Granted
        };
        assert_eq!(account_access(&world, 1), Some(expected));
        assert_eq!(account_access(&world, 2), Some(AccessState::Granted));
    }
}

#[test]
fn a_revoked_token_marks_the_account() {
    let world = World::synced();
    world.remote().identity_error = Some(FetchError::Failed(SyncError::Unauthorized));

    world.sync().unwrap();

    assert_eq!(account_access(&world, 1), Some(AccessState::Unauthorized));
}

#[test]
fn a_locked_keyring_is_reported_after_a_single_attempt() {
    let world = World::synced();
    world.keyring().failure = Some(SecretError::Locked);
    let uses = world.keyring().uses;

    let report = world.sync().unwrap();

    assert_eq!(world.keyring().uses, uses + 1);
    assert_eq!(report.keyring, Some(SecretError::Locked));
    assert_eq!(world.remote().calls.len(), 0);
    for id in [1, 2] {
        assert_eq!(account_access(&world, id), Some(AccessState::KeyringLocked));
    }
    assert_eq!(world.db().repos.len(), 2);
    let inbox = world.today(&world.ctx).unwrap();
    assert!(!inbox.all_good);
    assert_eq!(inbox.icon, IconColor::Yellow);

    world.keyring().failure = None;
    world.sync().unwrap();
    assert_eq!(account_access(&world, 1), Some(AccessState::Granted));
    assert!(world.today(&world.ctx).unwrap().all_good);
}

#[test]
fn an_unavailable_keyring_is_not_reported_as_locked() {
    let world = World::synced();
    world.keyring().failure = Some(SecretError::Unavailable);

    let report = world.sync().unwrap();

    assert_eq!(report.keyring, Some(SecretError::Unavailable));
    assert_eq!(account_access(&world, 1), Some(AccessState::Granted));
    assert!(!world.today(&world.ctx).unwrap().all_good);
}

#[test]
fn a_missing_token_is_reported() {
    let world = World::synced();
    world.keyring().tokens.remove("example-user");

    world.sync().unwrap();

    assert_eq!(account_access(&world, 1), Some(AccessState::Unauthorized));
    assert_eq!(account_access(&world, 2), Some(AccessState::Granted));
}

#[test]
fn the_context_account_limits_everything() {
    let mut world = World::synced();
    world.ctx = Context::local().for_account(AccountId(2));

    world.sync().unwrap();

    assert!(!world.remote().calls.iter().any(|c| c.ends_with(":alpha")));
    assert_eq!(world.today(&world.ctx).unwrap().sources.len(), 6);
}

/// Una cuenta con dos repositorios, ya sincronizada.
fn two_repos() -> World {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.remote().repos = vec![
        repo(10, 1, "example-user", "alpha"),
        repo(11, 1, "example-user", "gamma"),
    ];
    assert!(world.connect("example-user").is_ok());
    assert!(world.sync().is_ok());
    world.advance(60);
    world.remote().calls.clear();
    world
}

const PER_REPO: [Resource; 5] = [
    Resource::DependabotAlerts,
    Resource::SecretAlerts,
    Resource::PullRequests,
    Resource::Runs,
    Resource::Deployments,
];

fn everything(repo: u64) -> [(u64, RepoResource); 5] {
    RepoResource::ALL.map(|resource| (repo, resource))
}

#[test]
fn a_source_fails_while_any_of_its_repositories_has_an_unsolved_failure() {
    let world = two_repos();
    let synced_at = Timestamp(10_000_000);
    let failure = FetchError::Failed(SyncError::Server);
    for id in [10, 11] {
        world
            .remote()
            .errors
            .insert((RepoId(id), RepoResource::Deployments), failure);
    }
    world.sync().unwrap();
    assert_eq!(world.failing(1), [Resource::Deployments]);

    world.remote().errors.clear();
    world.advance(60);
    // Ni el descubrimiento ni los demás datos resuelven lo que no se ha vuelto a leer.
    world.sync_only(&[1], &[(10, RepoResource::Deployments)]);
    world.sync_only(&[1], &[(11, RepoResource::Runs)]);
    assert_eq!(world.failing(1), [Resource::Deployments]);
    assert!(!world.today(&world.ctx).unwrap().all_good);

    world.sync_only(&[], &[(11, RepoResource::Deployments)]);
    assert_eq!(world.failing(1), []);
    let inbox = world.today(&world.ctx).unwrap();
    assert!(inbox.all_good);
    // La fecha es la del dato más antiguo de ese recurso, no la de la última pasada.
    let source = inbox
        .sources
        .iter()
        .find(|s| s.resource == Resource::Deployments)
        .unwrap();
    assert_eq!(source.last_ok, Some(Timestamp(synced_at.0 + 120)));
}

#[test]
fn a_general_failure_leaves_what_was_asked_pending_until_it_is_read() {
    let world = two_repos();
    world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    world.sync_only(&[1], &[(10, RepoResource::Runs)]);
    assert_eq!(world.failing(1).len(), 6);
    world.remote().identity_error = None;
    world.advance(60);

    // Vuelve la red: se borra de todo menos de lo que se quería pedir y no se intentó.
    world.sync_only(&[1], &[]);
    assert_eq!(world.failing(1), [Resource::Runs]);

    world.sync_only(&[], &[(10, RepoResource::Runs)]);
    assert_eq!(world.failing(1), []);
}

#[test]
fn a_general_failure_is_cleared_by_reading_items_without_discovery() {
    let world = two_repos();
    world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    world.sync_only(&[1], &[]);
    world.remote().identity_error = None;
    world.advance(60);

    world.sync_only(&[], &[(10, RepoResource::Runs)]);

    // La lista de repositorios solo la confirma un descubrimiento.
    assert_eq!(world.failing(1), [Resource::Repos]);
}

#[test]
fn a_general_failure_stays_while_a_repository_has_no_data() {
    let world = two_repos();
    world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    world.sync_only(&[1], &[]);
    world.remote().identity_error = None;
    world
        .remote()
        .repos
        .push(repo(12, 1, "example-user", "delta"));
    world.advance(60);

    world.sync_only(&[1], &[]);
    assert_eq!(world.failing(1), PER_REPO);

    world.sync_only(&[], &everything(12));
    assert_eq!(world.failing(1), []);
}

#[test]
fn an_interrupted_account_stays_failing_until_the_rest_is_read() {
    let world = two_repos();
    let limited = (RepoId(10), RepoResource::DependabotAlerts);
    world
        .remote()
        .errors
        .insert(limited, FetchError::Failed(SyncError::RateLimited));
    world.sync().unwrap();
    assert_eq!(world.failing(1), PER_REPO);
    world.remote().errors.clear();
    world.advance(60);

    world.sync_only(&[1], &everything(10));
    // `gamma` se quedó sin pedir en los cinco recursos.
    assert_eq!(world.failing(1), PER_REPO);

    world.sync_only(&[], &everything(11));
    assert_eq!(world.failing(1), []);
}

#[test]
fn nothing_read_means_the_account_does_not_work_yet() {
    let world = two_repos();
    world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    world.sync_only(&[1], &[]);
    let failure = FetchError::Failed(SyncError::Network);
    world
        .remote()
        .errors
        .insert((RepoId(10), RepoResource::Runs), failure);
    world.advance(60);

    world.sync_only(&[], &[(10, RepoResource::Runs)]);

    assert_eq!(world.failing(1).len(), 6);
}

#[test]
fn a_repository_that_disappears_takes_its_failures_with_it() {
    let world = two_repos();
    let failure = FetchError::Failed(SyncError::Server);
    world
        .remote()
        .errors
        .insert((RepoId(11), RepoResource::Runs), failure);
    world.sync().unwrap();
    world.remote().repos.pop();
    world.advance(60);

    world.sync_only(&[1], &[(10, RepoResource::Runs)]);

    assert_eq!(world.failing(1), []);
    assert_eq!(world.db().failures.len(), 0);
}

#[test]
fn no_permission_on_data_read_before_is_still_a_failure() {
    let world = two_repos();
    world
        .remote()
        .errors
        .insert((RepoId(10), RepoResource::Runs), FetchError::NoPermission);
    world.sync().unwrap();
    world.advance(60);

    world.sync_only(&[1], &[(11, RepoResource::Runs)]);

    assert_eq!(world.failing(1), [Resource::Runs]);
}

#[test]
fn a_clock_that_goes_back_does_not_hide_a_failure() {
    let world = two_repos();
    world.advance(-3600);
    let failure = FetchError::Failed(SyncError::Server);
    world
        .remote()
        .errors
        .insert((RepoId(10), RepoResource::Runs), failure);

    world.sync_only(&[], &[(10, RepoResource::Runs)]);

    assert_eq!(world.failing(1), [Resource::Runs]);
}

#[test]
fn the_failure_of_an_excluded_repository_does_not_count() {
    let world = two_repos();
    let failure = FetchError::Failed(SyncError::Server);
    world
        .remote()
        .errors
        .insert((RepoId(10), RepoResource::Runs), failure);
    world.sync().unwrap();
    world.rules().excluded.push(Scope::Repo {
        owner: "example-user".to_owned(),
        name: "alpha".to_owned(),
    });
    world.advance(60);

    world.sync_only(&[], &[(11, RepoResource::Runs)]);

    assert_eq!(world.failing(1), []);
}

/// Excluye el primer repositorio de `World::synced`, con datos y fallos suyos en la caché.
fn excluded_later() -> World {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1)];
    world
        .remote()
        .errors
        .insert((RepoId(10), RepoResource::Runs), FetchError::NoPermission);
    assert!(world.sync().is_ok());
    assert_ne!(world.db().failures.len(), 0);
    world.rules().excluded.push(Scope::Repo {
        owner: "Example-User".to_owned(),
        name: "ALPHA".to_owned(),
    });
    world.remote().calls.clear();
    world.advance(100_000);
    world
}

/// Ni el repositorio ni nada suyo; la otra cuenta y la propia, intactas.
fn assert_forgotten(world: &World) {
    let db = world.db();
    assert_eq!(
        db.repos.iter().map(|r| r.id).collect::<Vec<_>>(),
        [RepoId(20)]
    );
    assert_eq!(db.alerts.len(), 0);
    assert!(db.states.keys().all(|&(repo, _)| repo == RepoId(20)));
    assert!(db.failures.keys().all(|&(repo, _)| repo == RepoId(20)));
    assert_eq!(db.accounts.len(), 2);
}

#[test]
fn an_excluded_repo_leaves_the_cache_even_if_discovery_fails() {
    for error in [SyncError::Unauthorized, SyncError::Network] {
        let world = excluded_later();
        world.remote().identity_error = Some(FetchError::Failed(error));

        assert!(world.sync().is_ok());

        assert_forgotten(&world);
    }
}

#[test]
fn an_excluded_repo_leaves_the_cache_even_with_the_keyring_locked() {
    let world = excluded_later();
    world.keyring().failure = Some(SecretError::Locked);

    assert!(world.sync().is_ok());

    assert_forgotten(&world);
}

#[test]
fn a_partial_pass_also_forgets_what_is_excluded() {
    let world = excluded_later();

    // La pasada ni siquiera toca esa cuenta.
    world.sync_only(&[], &[(20, RepoResource::Runs)]);

    assert_forgotten(&world);
}

#[test]
fn unreadable_rules_delete_nothing() {
    let world = excluded_later();
    *world.config.broken.lock().unwrap() = true;

    assert!(world.sync().is_err());

    assert_eq!(world.db().repos.len(), 2);
    assert_ne!(world.db().alerts.len(), 0);
}
