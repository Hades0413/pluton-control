//! Qué se avisa: solo lo nuevo.

use crate::fixtures::{NOW, url};
use pluton_domain::account::TokenIssue;
use pluton_domain::alert::Severity;
use pluton_domain::id::{AccountId, RepoId, RunId};
use pluton_domain::inbox::{InboxItem, RepoRef};
use pluton_domain::notice::{NoticeClass, NoticeMemory, Observation, QuietHours, Seen};
use pluton_domain::time::Timestamp;

const HOUR: i64 = 3600;
const ACCOUNT: AccountId = AccountId(1);

fn at(secs: i64) -> Timestamp {
    Timestamp(NOW.0 + secs)
}

fn repo(id: u64) -> RepoRef {
    RepoRef {
        id: RepoId(id),
        owner: "example-user".to_owned(),
        name: format!("sample-{id}"),
    }
}

fn alert(number: u32, severity: Severity, created: i64) -> InboxItem {
    InboxItem::DependencyAlert {
        repo: repo(1),
        number,
        severity,
        summary: "sample".to_owned(),
        package: "example".to_owned(),
        url: url(),
        created_at: at(created),
    }
}

fn critical(number: u32, created: i64) -> InboxItem {
    alert(number, Severity::Critical, created)
}

fn broken(since: i64) -> InboxItem {
    InboxItem::BrokenDefaultBranch {
        repo: repo(1),
        run_id: RunId(since.unsigned_abs()),
        workflow: "build".to_owned(),
        branch: "main".to_owned(),
        url: url(),
        broken_since: Some(at(since)),
        last_failed_at: None,
    }
}

fn token(issue: TokenIssue) -> InboxItem {
    InboxItem::Token {
        account_id: ACCOUNT,
        owner: "example-user".to_owned(),
        issue,
        url: url(),
    }
}

/// Observa la bandeja con todos los datos leídos en `read`, y devuelve lo nuevo (vaciándolo).
fn look(memory: &mut NoticeMemory, items: &[InboxItem], read: i64, now: i64) -> Vec<String> {
    let data = NoticeClass::ALL
        .into_iter()
        .map(|class| (RepoId(1), class, at(read)))
        .collect();
    memory.observe(
        &Observation {
            accounts: vec![ACCOUNT],
            items: items
                .iter()
                .map(|item| Seen {
                    item,
                    account: ACCOUNT,
                    postponed: false,
                })
                .collect(),
            data,
        },
        at(now),
    );
    let news = memory.pending.iter().cloned().collect();
    memory.discard_pending();
    news
}

#[test]
fn the_first_fill_is_silent_and_what_appears_later_is_not() {
    let mut memory = NoticeMemory::default();
    let old = [critical(1, -HOUR), broken(-HOUR)];

    assert_eq!(look(&mut memory, &old, 0, 0).len(), 0);
    let news = look(&mut memory, &[critical(1, -HOUR), critical(2, 10)], 60, 60);

    assert_eq!(news, ["alert:1:2"]);
    assert!(
        look(&mut memory, &[critical(2, 10)], 120, 120).is_empty(),
        "no se repite"
    );
}

#[test]
fn an_old_item_that_appears_between_two_readings_is_news() {
    let mut memory = NoticeMemory::default();
    let high = alert(1, Severity::High, -100 * HOUR);
    look(&mut memory, std::slice::from_ref(&high), 0, 0);

    // Una alerta antigua que sube a crítica.
    let news = look(&mut memory, &[critical(1, -100 * HOUR)], HOUR, HOUR);

    assert_eq!(news, ["alert:1:1"]);
}

#[test]
fn a_new_account_or_one_shown_again_is_silent() {
    let mut memory = NoticeMemory::default();
    look(&mut memory, &[critical(1, -HOUR)], 0, 0);

    // Se oculta (deja de verse) y se vuelve a mostrar más tarde, con datos de entonces.
    memory.observe(&Observation::default(), at(60));
    assert_eq!(memory.known.len(), 0);
    let again = look(&mut memory, &[critical(1, -HOUR), critical(2, 30)], 0, 120);

    assert_eq!(again.len(), 0);
}

#[test]
fn after_a_long_suspension_only_the_recent_is_news() {
    let mut memory = NoticeMemory::default();
    look(&mut memory, &[], 0, 0);
    let week = 7 * 24 * HOUR;

    // Al despertar, la caché sigue igual y luego llegan los datos.
    assert_eq!(look(&mut memory, &[], 0, week).len(), 0);
    let news = look(
        &mut memory,
        &[critical(1, 2 * HOUR), critical(2, week - HOUR)],
        week,
        week,
    );

    assert_eq!(news, ["alert:1:2"]);
}

#[test]
fn a_ci_that_is_fixed_and_breaks_again_is_news_but_the_same_streak_is_not() {
    let mut memory = NoticeMemory::default();
    look(&mut memory, &[], 0, 0);

    assert_eq!(
        look(&mut memory, &[broken(30)], 60, 60),
        ["ci:1:main:build"]
    );
    assert_eq!(look(&mut memory, &[broken(30)], 120, 120).len(), 0);
    look(&mut memory, &[], 180, 180);

    assert_eq!(
        look(&mut memory, &[broken(200)], 240, 240),
        ["ci:1:main:build"]
    );
}

#[test]
fn a_token_is_news_when_it_starts_expiring_and_when_it_is_rejected() {
    let mut memory = NoticeMemory::default();
    let expiring = token(TokenIssue::Expiring {
        expires_at: at(100 * HOUR),
    });
    look(&mut memory, &[], 0, 0);

    assert_eq!(
        look(&mut memory, std::slice::from_ref(&expiring), 0, 60),
        ["token:1"]
    );
    assert_eq!(look(&mut memory, &[expiring], 0, 120).len(), 0);
    assert_eq!(
        look(&mut memory, &[token(TokenIssue::Rejected)], 0, 180),
        ["token:1"]
    );
}

#[test]
fn an_account_seen_for_the_first_time_does_not_announce_its_token() {
    let mut memory = NoticeMemory::default();
    let rejected = token(TokenIssue::Rejected);

    assert_eq!(look(&mut memory, &[rejected], 0, 0).len(), 0);
}

#[test]
fn high_alerts_pull_requests_and_pending_approval_are_not_announced() {
    assert_eq!(NoticeClass::of(&alert(1, Severity::High, 0)), None);
    assert_eq!(NoticeClass::of(&token(TokenIssue::PendingApproval)), None);
}

#[test]
fn what_is_postponed_is_remembered_but_not_announced() {
    let mut memory = NoticeMemory::default();
    look(&mut memory, &[], 0, 0);
    let item = critical(1, 10);

    memory.observe(
        &Observation {
            accounts: vec![ACCOUNT],
            items: vec![Seen {
                item: &item,
                account: ACCOUNT,
                postponed: true,
            }],
            data: vec![(RepoId(1), NoticeClass::CriticalAlert, at(60))],
        },
        at(60),
    );

    assert_eq!(memory.pending.len(), 0);
    assert_eq!(look(&mut memory, &[item], 120, 120).len(), 0);
}

#[test]
fn quiet_hours_may_cross_midnight() {
    let night = QuietHours {
        from: 22 * 60,
        to: 8 * 60,
    };
    assert!(night.contains(23 * 60) && night.contains(0) && night.contains(7 * 60 + 59));
    assert!(!night.contains(8 * 60) && !night.contains(12 * 60));
    assert_eq!(night.left(23 * 60).as_secs(), 9 * 3600);

    let noon = QuietHours { from: 60, to: 120 };
    assert!(noon.contains(60) && !noon.contains(120) && !noon.contains(0));
    assert!(!QuietHours { from: 5, to: 5 }.is_valid());
    assert!(!QuietHours { from: 0, to: 1440 }.is_valid());
}

/// Regla: la hora de las lecturas se guarda de vez en cuando y toda junta. Si cada una venciera a su hora, casi cada
/// pasada escribiría el archivo.
#[test]
fn reading_times_are_saved_together_and_not_on_every_pass() {
    let mut memory = NoticeMemory::default();
    let mut pass = |now: i64, first: i64, second: i64| {
        let read = |id, secs| (RepoId(id), NoticeClass::BrokenCi, at(secs));
        let seen = Observation {
            accounts: vec![ACCOUNT],
            items: vec![],
            data: vec![read(1, first), read(2, second)],
        };
        memory.observe(&seen, at(now));
        memory.checked.values().copied().collect::<Vec<_>>()
    };

    assert_eq!(pass(0, 0, 0), [at(0), at(0)]);
    assert_eq!(pass(1700, 1700, 900), [at(0), at(0)]);
    assert_eq!(pass(1800, 1800, 900), [at(1800), at(900)]);
    // La segunda ya toca, y la primera aprovecha el viaje.
    assert_eq!(pass(2700, 2600, 2700), [at(2600), at(2700)]);
}
