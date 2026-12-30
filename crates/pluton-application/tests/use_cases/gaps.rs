//! Qué datos faltan y por qué.

use pluton_application::ports::{FetchError, RepoResource};
use pluton_application::{AppError, DataGap, DataStatus, GapReason, GetDataStatus};
use pluton_domain::id::RepoId;
use pluton_domain::labels::Scope;
use pluton_domain::sync::Resource;

use crate::fakes::{World, block_on, repo};

fn status(world: &World, resources: &[Resource]) -> Result<DataStatus, AppError> {
    block_on(
        GetDataStatus {
            data: &world.data,
            config: &world.config,
        }
        .execute(&world.ctx, resources),
    )
}

/// Dos cuentas con un repositorio cada una, conectadas y sin ningún dato leído.
fn unread() -> World {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.add_owner(2, "example-org");
    world.remote().repos = vec![
        repo(10, 1, "example-user", "alpha"),
        repo(20, 2, "example-org", "beta"),
    ];
    assert!(world.connect("example-user").is_ok());
    assert!(world.connect("example-org").is_ok());
    world
}

fn gap(resource: Resource, reason: GapReason, repos: usize) -> DataGap {
    DataGap {
        resource,
        reason,
        repos,
    }
}

fn fail(world: &World, repo: u64, resource: RepoResource, error: FetchError) {
    world
        .remote()
        .errors
        .insert((RepoId(repo), resource), error);
}

#[test]
fn without_reading_every_resource_of_every_repo_is_missing() {
    let world = unread();
    // Solo se descubren los repositorios: de ellos no se pide nada.
    world.sync_only(&[1, 2], &[]);

    let found = status(&world, &Resource::ALL).unwrap();

    let expected = RepoResource::ALL.map(|r| gap(r.into(), GapReason::NotSynced, 2));
    assert_eq!(found.gaps, expected);
    assert_eq!(found.pending_repos, 2);
    // Solo lo pedido.
    let asked = [Resource::Repos, Resource::Runs];
    assert_eq!(
        status(&world, &asked).unwrap().gaps,
        [gap(Resource::Runs, GapReason::NotSynced, 2)]
    );
}

#[test]
fn no_permission_is_a_gap_and_a_disabled_feature_is_not() {
    let world = World::synced();
    fail(
        &world,
        10,
        RepoResource::SecretAlerts,
        FetchError::NoPermission,
    );
    fail(
        &world,
        20,
        RepoResource::SecretAlerts,
        FetchError::NoPermission,
    );
    fail(
        &world,
        10,
        RepoResource::Deployments,
        FetchError::Unavailable,
    );
    world.sync().unwrap();

    let found = status(&world, &Resource::ALL).unwrap();

    assert_eq!(
        found.gaps,
        [gap(Resource::SecretAlerts, GapReason::NoPermission, 2)]
    );
    assert_eq!(found.pending_repos, 0);
}

#[test]
fn unread_and_denied_come_apart_in_a_stable_order() {
    let world = unread();
    fail(&world, 10, RepoResource::Runs, FetchError::NoPermission);
    world.sync_only(
        &[1, 2],
        &[(10, RepoResource::Runs), (20, RepoResource::PullRequests)],
    );

    let found = status(&world, &[Resource::Runs, Resource::PullRequests]).unwrap();

    assert_eq!(
        found.gaps,
        [
            gap(Resource::PullRequests, GapReason::NotSynced, 1),
            gap(Resource::Runs, GapReason::NotSynced, 1),
            gap(Resource::Runs, GapReason::NoPermission, 1),
        ]
    );
}

#[test]
fn excluded_and_hidden_repos_leave_no_gaps() {
    let world = unread();
    world.sync_only(&[1, 2], &[]);
    world.hide("example-org");

    let hidden = status(&world, &[Resource::Runs]).unwrap();
    assert_eq!(hidden.gaps, [gap(Resource::Runs, GapReason::NotSynced, 1)]);

    world.rules().excluded = vec![Scope::Repo {
        owner: "example-user".to_owned(),
        name: "alpha".to_owned(),
    }];
    assert_eq!(status(&world, &[Resource::Runs]).unwrap().gaps, []);
}
