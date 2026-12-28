//! La comprobación de versiones: como mucho una vez al día y sin molestar si falla.

use pluton_application::ports::FetchError;
use pluton_application::{AppError, CheckForUpdate, UpdateStatus};
use pluton_domain::link::GitHubUrl;
use pluton_domain::release::Release;
use pluton_domain::sync::SyncError;

use crate::fakes::{World, block_on, lock};

fn check(world: &World, force: bool) -> Result<UpdateStatus, AppError> {
    block_on(
        CheckForUpdate {
            source: &world.github,
            store: &world.data,
            config: &world.config,
            clock: &world.clock,
        }
        .execute(&world.ctx, force),
    )
}

fn asked(world: &World) -> usize {
    world.remote().calls.len()
}

fn release() -> Release {
    Release {
        version: "9.0.0".to_owned(),
        published_at: None,
        notes: String::new(),
        notes_truncated: false,
        url: GitHubUrl::token_settings(),
    }
}

#[test]
fn asks_at_most_once_a_day_unless_the_person_insists() {
    let world = World::new();
    world.remote().release = Some(Ok(Some(release())));

    let first = check(&world, false).unwrap();
    world.advance(86_399);
    let cached = check(&world, false).unwrap();
    assert_eq!(asked(&world), 1);
    assert_eq!(first, cached);
    assert_eq!(cached.checked.unwrap().latest, Some(release()));

    check(&world, true).unwrap();
    assert_eq!(asked(&world), 2);
    world.advance(86_400);
    check(&world, false).unwrap();
    assert_eq!(asked(&world), 3);
}

#[test]
fn turned_off_only_the_person_can_ask() {
    let world = World::new();
    world.remote().release = Some(Ok(None));
    lock(&world.config.preferences).check_updates = false;

    let quiet = check(&world, false).unwrap();
    assert_eq!(
        (asked(&world), quiet.automatic, quiet.checked),
        (0, false, None)
    );

    let asked_for = check(&world, true).unwrap();
    assert_eq!(asked(&world), 1);
    assert_eq!(asked_for.checked.unwrap().latest, None);
}

#[test]
fn a_failure_is_silent_when_automatic_and_not_retried_until_tomorrow() {
    let world = World::new();
    let network = FetchError::Failed(SyncError::Network);
    world.remote().release = Some(Err(network));

    assert_eq!(check(&world, false).unwrap().checked, None);
    assert_eq!(check(&world, false).unwrap().checked, None);
    assert_eq!(asked(&world), 1);
    assert_eq!(check(&world, true).unwrap_err(), AppError::Source(network));
}
