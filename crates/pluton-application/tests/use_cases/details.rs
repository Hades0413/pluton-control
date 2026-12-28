//! El detalle bajo demanda: solo de repositorios visibles y sin dejar nada en la caché.

use pluton_application::ports::FetchError;
use pluton_application::{AppError, GetDetail};
use pluton_domain::ci::{Conclusion, RunStatus};
use pluton_domain::id::RepoId;
use pluton_domain::labels::Scope;
use pluton_domain::pull_request::CommitCi;

use crate::fakes::{World, block_on, run};

fn details(
    world: &World,
) -> GetDetail<
    '_,
    crate::fakes::FakeGitHub,
    crate::fakes::FakeSecrets,
    crate::fakes::FakeData,
    crate::fakes::FakeConfig,
> {
    GetDetail {
        github: &world.github,
        secrets: &world.secrets,
        data: &world.data,
        config: &world.config,
    }
}

#[test]
fn pull_request_detail_carries_the_ci_of_its_last_commit() {
    let world = World::synced();
    world.remote().runs = vec![run(1, 10, RunStatus::Completed(Conclusion::Failure))];
    world.advance(3600);
    world.sync().unwrap();

    let (repo, detail, ci) =
        block_on(details(&world).pull_request(&world.ctx, RepoId(10), 7)).unwrap();

    assert_eq!((repo.name.as_str(), detail.number), ("alpha", 7));
    assert_eq!(ci, CommitCi::Failing);
}

#[test]
fn hidden_or_excluded_repositories_are_not_asked_for() {
    let world = World::synced();
    world.hide("example-user");
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-org".to_owned()));
    let uses = world.keyring().uses;

    for repo in [RepoId(10), RepoId(20), RepoId(99)] {
        let dependency = block_on(details(&world).dependency_alert(&world.ctx, repo, 1));
        let secret = block_on(details(&world).secret_alert(&world.ctx, repo, 1));
        let pull = block_on(details(&world).pull_request(&world.ctx, repo, 1));
        let code = block_on(details(&world).secret_code(&world.ctx, repo, 1, 0, 0));

        assert_eq!(code.unwrap_err(), AppError::NotFound);
        assert_eq!(dependency.unwrap_err(), AppError::NotFound);
        assert_eq!(secret.unwrap_err(), AppError::NotFound);
        assert_eq!(pull.unwrap_err(), AppError::NotFound);
    }
    assert_eq!(world.remote().calls, [] as [String; 0]);
    assert_eq!(world.keyring().uses, uses);
}

#[test]
fn errors_keep_their_meaning_and_gone_is_not_found() {
    let world = World::synced();
    for (failure, expected) in [
        (FetchError::Unavailable, AppError::NotFound),
        (
            FetchError::NoPermission,
            AppError::Source(FetchError::NoPermission),
        ),
    ] {
        world.remote().detail_error = Some(failure);

        let answer = block_on(details(&world).secret_alert(&world.ctx, RepoId(10), 1));

        assert_eq!(answer.unwrap_err(), expected);
    }
}
