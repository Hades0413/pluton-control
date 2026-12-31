//! Actuar en GitHub: qué se comprueba antes, qué queda apuntado y qué no llega a salir.

use pluton_application::ports::{FetchError, WriteError};
use pluton_application::{ActOnGitHub, AppError, ConnectAccount, RemoteError, ReuseToken};
use pluton_domain::detail::{MergeState, PullState};
use pluton_domain::id::{AccountId, RepoId, RunId};
use pluton_domain::labels::{Label, Scope};
use pluton_domain::remote::{
    ActionKind, ActionOutcome, MergeMethod, PullNow, RemoteAction, Verdict,
};
use pluton_domain::sync::SyncError;

use crate::fakes::{
    FakeClock, FakeConfig, FakeData, FakeGitHub, FakeLocal, FakeSecrets, HEAD, World, block_on,
    lock, ready_pull,
};

type Remote<'a> =
    ActOnGitHub<'a, FakeGitHub, FakeSecrets, FakeData, FakeConfig, FakeClock, FakeLocal>;

fn remote(world: &World) -> Remote<'_> {
    ActOnGitHub {
        github: &world.github,
        secrets: &world.secrets,
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        journal: &world.local,
    }
}

fn act(world: &World, action: &RemoteAction) -> Result<Option<u32>, RemoteError> {
    block_on(remote(world).execute(&world.ctx, RepoId(10), action))
}

fn merge() -> RemoteAction {
    RemoteAction::Merge {
        number: 7,
        method: MergeMethod::Squash,
        head: HEAD.to_owned(),
        base: "main".to_owned(),
    }
}

fn approve() -> RemoteAction {
    RemoteAction::Review {
        number: 7,
        verdict: Verdict::Approve,
        body: String::new(),
        head: HEAD.to_owned(),
    }
}

fn written(world: &World) -> Vec<(ActionKind, Option<u64>, ActionOutcome)> {
    lock(&world.local.actions)
        .iter()
        .map(|entry| (entry.kind, entry.target, entry.outcome))
        .collect()
}

#[test]
fn a_ready_pull_is_merged_once_and_written_down() {
    let world = World::synced();

    assert_eq!(act(&world, &merge()), Ok(None));

    assert_eq!(world.remote().acted, [merge()]);
    assert_eq!(
        written(&world),
        [(ActionKind::Merge, Some(7), ActionOutcome::Done)]
    );
}

#[test]
fn what_is_not_ready_or_has_moved_is_never_sent() {
    let world = World::synced();
    let blocked = PullNow {
        merge_state: MergeState::Blocked,
        ..ready_pull()
    };
    let red = PullNow {
        merge_state: MergeState::Unstable,
        ..ready_pull()
    };
    let moved = PullNow {
        head: HEAD.replace('0', "f"),
        ..ready_pull()
    };
    let closed = PullNow {
        state: PullState::Closed,
        ..ready_pull()
    };
    for (now, action, expected) in [
        (blocked.clone(), merge(), RemoteError::NotReady),
        (red, merge(), RemoteError::NotReady),
        (moved.clone(), merge(), RemoteError::HeadMoved),
        (moved, approve(), RemoteError::HeadMoved),
        (closed, approve(), RemoteError::NotReady),
    ] {
        world.remote().pull_now = Some(now);
        assert_eq!(act(&world, &action), Err(expected));
    }
    assert_eq!(world.remote().acted, []);
    assert_eq!(written(&world), []);

    // Aprobar es justo lo que desbloquea.
    world.remote().pull_now = Some(blocked);
    assert_eq!(act(&world, &approve()), Ok(None));
}

#[test]
fn hidden_and_excluded_repositories_are_out_of_reach() {
    let world = World::synced();
    world.hide("example-user");
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-org".to_owned()));
    let calls = world.remote().calls.len();

    for repo in [RepoId(10), RepoId(20), RepoId(99)] {
        let answer = block_on(remote(&world).execute(&world.ctx, repo, &merge()));
        assert_eq!(answer, Err(RemoteError::App(AppError::NotFound)));
        let powers = block_on(remote(&world).powers(&world.ctx, repo));
        assert_eq!(powers, Err(AppError::NotFound));
    }
    assert_eq!(world.remote().calls.len(), calls);
}

#[test]
fn without_a_place_to_write_it_down_nothing_is_done() {
    let world = World::synced();
    *world.local.broken.lock().unwrap() = true;

    assert_eq!(act(&world, &merge()), Err(RemoteError::NotRecorded));
    assert_eq!(world.remote().acted, []);
}

#[test]
fn a_lost_answer_stays_as_uncertain_and_is_not_repeated() {
    let world = World::synced();
    let cancel = RemoteAction::Cancel { run: RunId(5) };
    for (error, outcome) in [
        (WriteError::Uncertain, ActionOutcome::Uncertain),
        (WriteError::RunState, ActionOutcome::Refused),
        (
            WriteError::Fetch(FetchError::Failed(SyncError::Network)),
            ActionOutcome::NotSent,
        ),
    ] {
        world.remote().act_error = Some(error);
        world.remote().acted.clear();
        assert_eq!(act(&world, &cancel), Err(RemoteError::Write(error)));
        assert_eq!(world.remote().acted.len(), 1);
        assert_eq!(
            *written(&world).last().unwrap(),
            (ActionKind::Cancel, Some(5), outcome),
            "{error:?}"
        );
    }
}

#[test]
fn a_new_pull_brings_its_number_and_texts_are_not_kept() {
    let world = World::synced();
    let create = RemoteAction::Create {
        title: "Un título que no se guarda".to_owned(),
        body: String::new(),
        head: "feature/x".to_owned(),
        base: "main".to_owned(),
        commit: HEAD.to_owned(),
        draft: false,
    };

    assert_eq!(act(&world, &create), Ok(Some(12)));
    assert_eq!(
        written(&world),
        [(ActionKind::Create, Some(12), ActionOutcome::Done)]
    );
}

#[test]
fn the_history_starts_with_the_latest_and_leaves_out_what_is_excluded() {
    let world = World::synced();
    act(&world, &merge()).unwrap();
    act(&world, &RemoteAction::Close { number: 9 }).unwrap();
    let history = || block_on(remote(&world).history(&world.ctx)).unwrap();
    assert_eq!(
        history().iter().map(|each| each.id).collect::<Vec<_>>(),
        [2, 1]
    );

    world
        .rules()
        .excluded
        .push(Scope::Owner("example-user".to_owned()));
    assert_eq!(history(), []);
}

#[test]
fn one_token_reaches_the_owners_that_are_not_there_yet() {
    let world = World::synced();
    world.remote().owners = ["example-user", "Secret-Org", "new-org"]
        .map(str::to_owned)
        .to_vec();
    world
        .rules()
        .excluded
        .push(Scope::Owner("secret-org".to_owned()));
    let reuse = ReuseToken {
        connect: ConnectAccount {
            identity: &world.github,
            secrets: &world.secrets,
            data: &world.data,
            config: &world.config,
        },
    };

    let found = block_on(reuse.candidates(&world.ctx, AccountId(1)));
    assert_eq!(found, Ok(vec!["new-org".to_owned()]));

    let excluded = block_on(reuse.execute(&world.ctx, AccountId(1), "secret-org"));
    assert_eq!(excluded.unwrap_err(), AppError::OwnerExcluded);
    let unknown = block_on(reuse.candidates(&world.ctx, AccountId(77)));
    assert_eq!(unknown, Err(AppError::AccountNotFound));
}

/// Decisión de la persona: lo de trabajo y lo de clientes no se toca salvo que lo active a propósito.
#[test]
fn a_labeled_repository_is_left_alone_until_the_person_opts_in() {
    for label in [Label::Work, Label::Client] {
        let world = World::synced();
        world.rules().labels = vec![(Scope::Owner("example-user".to_owned()), label)];

        assert_eq!(act(&world, &merge()), Err(RemoteError::LabelLocked));
        assert_eq!(act(&world, &approve()), Err(RemoteError::LabelLocked));
        assert!(world.remote().acted.is_empty() && written(&world).is_empty());
        let powers = block_on(remote(&world).powers(&world.ctx, RepoId(10)));
        assert!(powers.is_ok_and(|powers| powers.label_locked));

        lock(&world.config.preferences).interface.act_on_labeled = true;
        assert_eq!(act(&world, &merge()), Ok(None));
    }
}

/// Cambiar la rama de destino no cambia el commit: sin mirarla, se fusionaría en otro sitio del que se dijo.
#[test]
fn a_pull_that_now_goes_elsewhere_is_not_merged() {
    let world = World::synced();
    world.remote().pull_now = Some(PullNow {
        base: "release".to_owned(),
        ..ready_pull()
    });
    assert_eq!(act(&world, &merge()), Err(RemoteError::HeadMoved));
    assert!(world.remote().acted.is_empty() && written(&world).is_empty());
}

/// Alguien ha subido otro commit a la rama: el PR nacería con algo que no se ha enseñado.
#[test]
fn a_pull_is_not_created_from_a_branch_that_has_moved() {
    let world = World::synced();
    world.remote().branch_now = Some("f".repeat(40));
    let create = RemoteAction::Create {
        title: "Uno".to_owned(),
        body: String::new(),
        head: "feature/x".to_owned(),
        base: "main".to_owned(),
        commit: HEAD.to_owned(),
        draft: false,
    };
    assert_eq!(act(&world, &create), Err(RemoteError::HeadMoved));
    assert!(world.remote().acted.is_empty() && written(&world).is_empty());
}
