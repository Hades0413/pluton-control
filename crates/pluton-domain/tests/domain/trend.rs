//! La evolución: lo que no se sabe no es cero.

use pluton_domain::access::Availability;
use pluton_domain::id::RepoId;
use pluton_domain::repo::{AlertCounts, CiStatus, RepoFreshness, RepoHealth};
use pluton_domain::time::Timestamp;
use pluton_domain::trend::{FRESH_SECS, Measure, Snapshot, TREND_DAYS, record, snapshot};

const NOW: Timestamp = Timestamp(10_000_000);

fn health(id: u64, critical: u32, updated: Option<Timestamp>) -> RepoHealth {
    RepoHealth {
        repo_id: RepoId(id),
        dependabot: Availability::Known(AlertCounts {
            critical,
            ..AlertCounts::default()
        }),
        secrets: Availability::Known(0),
        open_pull_requests: Availability::Known(2),
        default_branch_ci: Availability::Known(CiStatus::Broken),
        updated: RepoFreshness {
            dependabot: updated,
            pull_requests: updated,
            runs: updated,
            ..RepoFreshness::default()
        },
    }
}

fn pulls(day: i32, scope: u16, value: u32, counted: u32) -> Snapshot {
    Snapshot {
        day,
        scope,
        alerts: None,
        pull_requests: Some(Measure {
            value,
            counted,
            total: 4,
        }),
        broken: None,
    }
}

#[test]
fn sums_only_what_was_read_recently_and_says_over_how_many() {
    let stale = Timestamp(NOW.0 - FRESH_SECS - 1);
    let mut blocked = health(3, 9, Some(NOW));
    blocked.dependabot = Availability::NoPermission;
    let repos = [health(1, 2, Some(NOW)), health(2, 5, Some(stale)), blocked];

    let taken = snapshot(1, 0, &repos, NOW);

    let alerts = taken.alerts.unwrap();
    // El atrasado cuenta en el total pero no en la suma; el sin permiso, en ninguno.
    assert_eq!(
        (alerts.value.critical, alerts.counted, alerts.total),
        (2, 1, 2)
    );
    assert_eq!(taken.pull_requests.unwrap().value, 4);
    assert_eq!(taken.broken.unwrap().value, 2);
}

#[test]
fn nothing_read_is_a_gap_and_not_a_zero() {
    let mut unread = health(1, 0, None);
    unread.dependabot = Availability::NotSynced;
    unread.open_pull_requests = Availability::NoPermission;
    unread.default_branch_ci = Availability::Unavailable;

    let taken = snapshot(1, 0, &[unread], NOW);

    assert!(taken.is_empty());
    assert!(snapshot(1, 0, &[], NOW).is_empty());
    let mut history = Vec::new();
    assert!(!record(&mut history, taken));
    assert_eq!(history, []);
}

#[test]
fn a_poorer_reading_does_not_replace_a_fuller_one_of_the_same_day() {
    let mut history = vec![pulls(5, 1, 10, 4)];

    assert!(!record(&mut history, pulls(5, 1, 2, 1)));
    assert_eq!(history[0].pull_requests.unwrap().value, 10);
    assert!(record(&mut history, pulls(5, 1, 7, 4)));
    assert_eq!(history[0].pull_requests.unwrap().value, 7);
}

#[test]
fn after_changing_what_is_counted_today_is_replaced_and_earlier_days_are_kept() {
    let mut history = vec![pulls(4, 1, 10, 4), pulls(5, 1, 10, 4)];

    record(&mut history, pulls(5, 2, 3, 1));

    assert_eq!(history[0], pulls(4, 1, 10, 4));
    assert_eq!(history[1], pulls(5, 2, 3, 1));
}

#[test]
fn keeps_days_in_order_and_only_the_latest_ones() {
    let mut history = Vec::new();
    let days = i32::try_from(TREND_DAYS).unwrap();
    for day in (0..days + 10).rev() {
        record(&mut history, pulls(day, 0, 1, 1));
    }
    assert_eq!(history.len(), TREND_DAYS);
    assert_eq!(history.first().unwrap().day, 10);
    assert!(history.windows(2).all(|pair| pair[0].day < pair[1].day));
}
