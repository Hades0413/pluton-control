//! Los avisos, con la sincronización de verdad sobre los falsos.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

use std::time::Duration;

use pluton_application::{
    AnnounceNews, Announcement, Conditions, ForgetExcluded, PostponeItems, restore_items,
};
use pluton_application::{AppError, ports::TriageStore as _};
use pluton_domain::alert::AlertKind;
use pluton_domain::labels::Scope;
use pluton_domain::notice::{NoticeClass, QuietHours, SETTLE};
use pluton_domain::preferences::Preferences;
use pluton_domain::triage::Postpone;

use crate::fakes::{World, block_on, critical, leaked, lock};

const NOON: Conditions = Conditions {
    minute: 12 * 60,
    watching: false,
};

fn announce(world: &World, conditions: Conditions) -> Result<Announcement, AppError> {
    let use_case = AnnounceNews {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        state: &world.local,
    };
    block_on(use_case.execute(&world.ctx, conditions))
}

fn said(world: &World, conditions: Conditions) -> Announcement {
    announce(world, conditions).unwrap()
}

/// Sincroniza un minuto después, mira y vuelve a mirar pasado el margen para juntar novedades.
fn after_sync(world: &World) -> Announcement {
    world.advance(60);
    world.sync().unwrap();
    said(world, NOON);
    world.advance(i64::try_from(SETTLE.as_secs()).unwrap() + 1);
    said(world, NOON)
}

/// Ya sincronizada y mirada una vez, con algo antiguo en la bandeja.
fn watched() -> World {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1)];
    world.advance(60);
    world.sync().unwrap();
    assert_eq!(said(&world, NOON), Announcement::default());
    world
}

#[test]
fn the_first_look_is_silent_and_news_are_grouped_once() {
    let world = watched();

    world.remote().alerts = vec![critical(10, 1), critical(10, 2), leaked(10, 3)];
    world.advance(60);
    world.sync().unwrap();
    let waiting = said(&world, NOON);
    assert_eq!(waiting.digest, None);
    assert_eq!(waiting.wake_in, Some(SETTLE));
    world.advance(31);
    let digest = said(&world, NOON).digest.unwrap();

    assert_eq!(
        digest.counts,
        [
            (NoticeClass::LeakedSecret, 1),
            (NoticeClass::CriticalAlert, 1)
        ]
    );
    // Sin activarlo no hay nombres, y con dos no hay elemento que abrir.
    assert_eq!(digest.repos, [] as [String; 0]);
    assert_eq!(digest.single, None);
    // Ni otra vez ahora ni tras reiniciar (la memoria es lo guardado).
    assert_eq!(after_sync(&world), Announcement::default());
}

#[test]
fn a_single_one_can_be_opened_and_names_are_opt_in() {
    let world = watched();
    lock(&world.config.preferences).notices.repo_names = true;

    world.remote().alerts = vec![critical(10, 1), critical(10, 2)];
    let digest = after_sync(&world).digest.unwrap();

    assert_eq!(digest.single.as_deref(), Some("alert:10:2"));
    assert_eq!(digest.repos, ["example-user/alpha"]);
}

#[test]
fn nothing_with_notices_off_muted_or_while_looking() {
    for quietened in 0..3 {
        let world = watched();
        {
            let mut preferences = lock(&world.config.preferences);
            match quietened {
                0 => preferences.notices.enabled = false,
                1 => preferences.notices.muted = vec![NoticeClass::CriticalAlert],
                _ => {}
            }
        }
        let conditions = Conditions {
            watching: quietened == 2,
            ..NOON
        };
        world.remote().alerts = vec![critical(10, 1), critical(10, 2)];
        world.advance(60);
        world.sync().unwrap();
        said(&world, conditions);
        world.advance(31);
        assert_eq!(said(&world, conditions).digest, None, "{quietened}");

        // Al volver a avisar, aquello ya es sabido.
        *lock(&world.config.preferences) = Preferences::default();
        assert_eq!(after_sync(&world), Announcement::default(), "{quietened}");
    }
}

#[test]
fn hidden_excluded_and_postponed_are_never_announced() {
    let world = watched();
    world.hide("example-org");
    world.rules().excluded = vec![Scope::Repo {
        owner: "example-user".to_owned(),
        name: "alpha".to_owned(),
    }];
    world.remote().alerts = vec![critical(10, 2), critical(20, 3)];
    assert_eq!(after_sync(&world), Announcement::default());

    let world = watched();
    world.remote().alerts = vec![critical(10, 1), critical(10, 2)];
    world.advance(60);
    world.sync().unwrap();
    said(&world, NOON);
    postpone(&world, &["alert:10:2"], Postpone::Week).unwrap();
    world.advance(31);
    assert_eq!(said(&world, NOON).digest, None);
}

#[test]
fn quiet_hours_end_in_a_single_summary() {
    let world = watched();
    lock(&world.config.preferences).notices.quiet = Some(QuietHours {
        from: 22 * 60,
        to: 8 * 60,
    });
    let night = Conditions {
        minute: 23 * 60,
        watching: false,
    };
    for number in 2..4 {
        world.remote().alerts = (1..=number).map(|each| critical(10, each)).collect();
        world.advance(3600);
        world.sync().unwrap();
        let quiet = said(&world, night);
        assert_eq!(quiet.digest, None);
        assert_eq!(quiet.wake_in, Some(Duration::from_mins(5)));
    }

    let morning = Conditions {
        minute: 8 * 60,
        watching: false,
    };
    let digest = said(&world, morning).digest.unwrap();
    assert_eq!(digest.counts, [(NoticeClass::CriticalAlert, 2)]);
}

#[test]
fn if_what_was_announced_cannot_be_saved_nothing_is_announced() {
    let world = watched();
    world.remote().alerts = vec![critical(10, 1), critical(10, 2)];
    world.advance(60);
    world.sync().unwrap();
    said(&world, NOON);
    world.advance(31);

    *lock(&world.local.broken) = true;

    assert!(announce(&world, NOON).is_err());
}

fn postpone(world: &World, keys: &[&str], how: Postpone) -> Result<usize, AppError> {
    let use_case = PostponeItems {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        triage: &world.local,
    };
    let keys: Vec<String> = keys.iter().map(|&key| key.to_owned()).collect();
    block_on(use_case.execute(&world.ctx, &keys, how))
}

#[test]
fn postponing_takes_it_out_of_today_and_it_can_be_recovered() {
    let world = watched();

    assert_eq!(postpone(&world, &["alert:10:1"], Postpone::Day), Ok(1));
    let inbox = world.today(&world.ctx).unwrap();
    assert_eq!(inbox.items, []);
    assert_eq!(inbox.postponed.len(), 1);
    assert!(!inbox.all_good);

    block_on(restore_items(
        &world.local,
        &world.ctx,
        vec!["alert:10:1".to_owned()],
    ))
    .unwrap();
    assert_eq!(world.today(&world.ctx).unwrap().items.len(), 1);

    // Lo que no está en la bandeja no se apunta, y un secreto necesita fecha.
    assert_eq!(postpone(&world, &["alert:10:99"], Postpone::Day), Ok(0));
    world.remote().alerts = vec![leaked(10, 5)];
    world.advance(60);
    world.sync().unwrap();
    assert_eq!(
        postpone(&world, &["secret:10:5"], Postpone::UntilChange),
        Err(AppError::SecretNeedsDate)
    );
}

#[test]
fn if_what_was_postponed_cannot_be_read_everything_shows() {
    let world = watched();
    *lock(&world.local.broken) = true;

    let inbox = world.today(&world.ctx).unwrap();

    assert_eq!(inbox.items.len(), 1);
    assert!(!inbox.triage_readable);
}

#[test]
fn excluding_forgets_what_was_stored_and_decided() {
    let world = watched();
    postpone(&world, &["alert:10:1"], Postpone::Week).unwrap();
    world.rules().excluded = vec![Scope::Owner("example-user".to_owned())];

    block_on(
        ForgetExcluded {
            data: &world.data,
            config: &world.config,
            state: &world.local,
        }
        .execute(&world.ctx),
    )
    .unwrap();

    assert!(world.db().repos.iter().all(|repo| repo.name != "alpha"));
    let triage = block_on(world.local.triage(&world.ctx)).unwrap();
    assert_eq!(triage.mutes, []);
    assert!(
        lock(&world.local.memory)
            .known
            .values()
            .all(|known| known.owner != "example-user")
    );
}

#[test]
fn a_notice_never_carries_where_a_secret_is() {
    let world = watched();
    lock(&world.config.preferences).notices.repo_names = true;
    let mut secret = leaked(10, 7);
    secret.kind = AlertKind::SecretScanning {
        secret_type: "example".to_owned(),
        path: Some("path-sentinel.env".to_owned()),
        line: Some(4321),
    };

    world.remote().alerts = vec![critical(10, 1), secret];
    let digest = after_sync(&world).digest.unwrap();

    assert_eq!(digest.counts, [(NoticeClass::LeakedSecret, 1)]);
    let shown = format!("{digest:?}");
    assert!(
        !shown.contains("path-sentinel") && !shown.contains("4321"),
        "{shown}"
    );
}
