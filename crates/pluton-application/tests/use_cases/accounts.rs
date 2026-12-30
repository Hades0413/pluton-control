//! Alta, baja, llavero y centinela del token.

use pluton_application::ports::{FetchError, SecretError, SecretStore};
use pluton_application::{AppError, ConnectAccount, Context, SecretString};
use pluton_domain::id::AccountId;
use pluton_domain::labels::Scope;
use pluton_domain::sync::{Resource, SyncError};

use crate::fakes::{SENTINEL, World, block_on, critical, job, lock, repo, success};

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

#[test]
fn a_renamed_owner_keeps_one_account_and_no_token_under_the_old_name() {
    let world = World::new();
    world.add_owner(1, "old-name");
    world.connect("old-name").unwrap();
    // El mismo identificador, con otro nombre.
    world.add_owner(1, "new-name");

    world.connect("new-name").unwrap();

    assert_eq!(world.db().accounts.len(), 1);
    assert_eq!(world.db().accounts[0].owner, "new-name");
    let tokens: Vec<_> = world.keyring().tokens.keys().cloned().collect();
    assert_eq!(tokens, ["new-name"]);
}

#[test]
fn renaming_does_not_bring_back_an_owner_excluded_by_its_old_name() {
    let world = World::new();
    world.add_owner(1, "old-name");
    world.connect("old-name").unwrap();
    world.add_owner(1, "new-name");
    world
        .rules()
        .excluded
        .push(Scope::Owner("old-name".to_owned()));

    assert_eq!(
        world.connect("new-name").unwrap_err(),
        AppError::OwnerExcluded
    );
    assert_eq!(world.db().accounts[0].owner, "old-name");
}

/// Un llavero que anota si, al guardar el token, la caché ya nombraba la cuenta.
struct Watching<'a> {
    world: &'a World,
    named: std::sync::Mutex<Vec<bool>>,
}

impl SecretStore for Watching<'_> {
    async fn token(&self, ctx: &Context, owner: &str) -> Result<Option<SecretString>, SecretError> {
        self.world.secrets.token(ctx, owner).await
    }

    async fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        let known = self.world.db().accounts.iter().any(|a| a.owner == owner);
        lock(&self.named).push(known);
        self.world.secrets.set_token(ctx, owner, token).await
    }

    async fn delete_token(&self, ctx: &Context, owner: &str) -> Result<(), SecretError> {
        self.world.secrets.delete_token(ctx, owner).await
    }
}

#[test]
fn the_account_is_recorded_before_its_token_so_an_interruption_leaves_no_orphan() {
    let world = World::new();
    world.add_owner(1, "example-user");
    let secrets = Watching {
        world: &world,
        named: std::sync::Mutex::default(),
    };
    let use_case = ConnectAccount {
        identity: &world.github,
        secrets: &secrets,
        data: &world.data,
        config: &world.config,
    };

    block_on(use_case.execute(&world.ctx, "example-user", SecretString::from(SENTINEL))).unwrap();

    assert_eq!(*lock(&secrets.named), [true]);
}

#[test]
fn a_keyring_that_fails_leaves_no_account() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.keyring().failure = Some(SecretError::Locked);

    assert!(world.connect("example-user").is_err());
    assert_eq!(world.db().accounts.len(), 0);
}

#[test]
fn reconnecting_a_renamed_account_keeps_the_token_of_who_took_its_old_name() {
    let world = World::new();
    world.add_owner(1, "foo");
    assert!(world.connect("foo").is_ok());
    // La 1 pasa a llamarse «bar» y la 2 se queda con «foo», aquí escrito con otra mayúscula.
    world.add_owner(1, "bar");
    world.add_owner(2, "foo");
    world.remote().identities.get_mut("foo").unwrap().owner = "Foo".to_owned();
    assert!(world.connect("foo").is_ok());

    assert!(world.connect("bar").is_ok());

    let tokens = world.keyring().tokens.len();
    assert!(world.keyring().tokens.contains_key("bar"));
    assert_eq!(tokens, 2);
}

/// La 1 se conecta como «foo» y se renombra sin volver a conectarla; la 2 se queda con «foo» y se conecta.
fn after_a_name_changes_hands() -> World {
    let world = World::new();
    world.add_owner(1, "foo");
    assert!(world.connect("foo").is_ok());
    world.add_owner(2, "foo");
    assert!(world.connect("foo").is_ok());
    world
}

#[test]
fn a_name_belongs_to_a_single_account() {
    let world = after_a_name_changes_hands();
    let ids: Vec<_> = world.db().accounts.iter().map(|each| each.id).collect();
    assert_eq!(ids, [AccountId(2)]);
    assert_eq!(world.keyring().tokens.len(), 1);
}

#[test]
fn disconnecting_who_took_the_name_leaves_no_token() {
    let world = after_a_name_changes_hands();

    let two = Context::local().for_account(AccountId(2));
    world.disconnect(&two).unwrap();

    assert_eq!(world.keyring().tokens.len(), 0);
    assert_eq!(world.db().accounts.len(), 0);
}

#[test]
fn renaming_who_took_the_name_leaves_no_token_under_the_old_one() {
    let world = after_a_name_changes_hands();
    world.add_owner(2, "bar");
    assert!(world.connect("bar").is_ok());

    let names: Vec<_> = world.keyring().tokens.keys().cloned().collect();
    assert_eq!(names, ["bar"]);
}
