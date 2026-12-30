//! Posponer y ocultar en «Hoy».

use crate::fixtures::{NOW, url};
use pluton_domain::account::TokenIssue;
use pluton_domain::alert::Severity;
use pluton_domain::id::{AccountId, DeploymentId, RepoId, RunId};
use pluton_domain::inbox::{InboxItem, RepoRef};
use pluton_domain::time::Timestamp;
use pluton_domain::triage::{MAX_MUTES, Postpone, SecretNeedsDate, Triage};

const DAY: i64 = 86_400;

fn later(secs: i64) -> Timestamp {
    Timestamp(NOW.0 + secs)
}

fn repo() -> RepoRef {
    RepoRef {
        id: RepoId(1),
        owner: "example-user".to_owned(),
        name: "sample".to_owned(),
    }
}

fn secret(number: u32) -> InboxItem {
    InboxItem::LeakedSecret {
        repo: repo(),
        number,
        secret_type: "Sample".to_owned(),
        path: None,
        line: None,
        url: url(),
        created_at: NOW,
    }
}

fn alert(number: u32, severity: Severity) -> InboxItem {
    InboxItem::DependencyAlert {
        repo: repo(),
        number,
        severity,
        summary: "sample".to_owned(),
        package: "example".to_owned(),
        url: url(),
        created_at: NOW,
    }
}

fn broken(run: u64, since: Option<i64>) -> InboxItem {
    InboxItem::BrokenDefaultBranch {
        repo: repo(),
        run_id: RunId(run),
        workflow: "build".to_owned(),
        branch: "main".to_owned(),
        url: url(),
        broken_since: since.map(later),
        last_failed_at: None,
    }
}

fn pull(sha: &str) -> InboxItem {
    InboxItem::GreenPullRequest {
        repo: repo(),
        number: 3,
        title: "sample".to_owned(),
        sha: sha.to_owned(),
        url: url(),
        created_at: None,
    }
}

fn token(issue: TokenIssue) -> InboxItem {
    InboxItem::Token {
        account_id: AccountId(1),
        owner: "example-user".to_owned(),
        issue,
        url: url(),
    }
}

fn muted(items: &[InboxItem], how: Postpone) -> Triage {
    let mut triage = Triage::default();
    assert!(triage.postpone(items, how, NOW).is_ok());
    triage
}

fn hidden(triage: &Triage, item: InboxItem, at: i64) -> bool {
    triage.split(vec![item], later(at)).1.len() == 1
}

#[test]
fn comes_back_when_the_time_is_up() {
    for (how, days) in [
        (Postpone::Day, 1),
        (Postpone::Week, 7),
        (Postpone::Month, 30),
    ] {
        let triage = muted(&[alert(1, Severity::High)], how);

        assert!(hidden(&triage, alert(1, Severity::High), days * DAY - 1));
        assert!(!hidden(&triage, alert(1, Severity::High), days * DAY));
    }
}

#[test]
fn comes_back_when_it_gets_worse() {
    let triage = muted(&[alert(1, Severity::High)], Postpone::Week);
    assert!(!hidden(&triage, alert(1, Severity::Critical), 1));

    let expiring = TokenIssue::Expiring {
        expires_at: later(DAY),
    };
    let triage = muted(&[token(expiring)], Postpone::Month);
    assert!(hidden(&triage, token(expiring), DAY - 1));
    assert!(!hidden(&triage, token(expiring), DAY), "ya caducó");
    assert!(!hidden(&triage, token(TokenIssue::Rejected), 1));
}

#[test]
fn hidden_until_it_changes() {
    let triage = muted(&[pull("aaa")], Postpone::UntilChange);
    assert!(hidden(&triage, pull("aaa"), 400 * DAY));
    assert!(!hidden(&triage, pull("bbb"), 1));

    // Con plazo, un commit nuevo no lo trae de vuelta: no es peor.
    let triage = muted(&[pull("aaa")], Postpone::Week);
    assert!(hidden(&triage, pull("bbb"), 1));
}

#[test]
fn a_fixed_ci_that_breaks_again_is_another_item() {
    for how in [Postpone::Month, Postpone::UntilChange] {
        let triage = muted(&[broken(5, Some(-100))], how);

        // Otro fallo de la misma racha, o sin saber dónde empezó.
        assert!(hidden(&triage, broken(6, Some(-100)), 10));
        assert!(hidden(&triage, broken(7, None), 10));
        assert!(!hidden(&triage, broken(9, Some(5)), 10));
    }
}

#[test]
fn a_leaked_secret_can_be_postponed_but_never_hidden_for_good() {
    let mut triage = Triage::default();
    let items = [alert(1, Severity::High), secret(2)];

    let refused = triage.postpone(&items, Postpone::UntilChange, NOW);

    assert_eq!(refused, Err(SecretNeedsDate));
    assert!(triage.mutes.is_empty(), "todo o nada");
    triage.postpone(&items, Postpone::Month, NOW).unwrap();
    assert!(hidden(&triage, secret(2), 30 * DAY - 1));
    assert!(!hidden(&triage, secret(2), 30 * DAY));
    // Ni aunque se escriba a mano en el archivo.
    triage.mutes[1].until = None;
    assert!(!hidden(&triage, secret(2), 1));
}

#[test]
fn can_be_recovered_and_only_affects_what_was_chosen() {
    let mut triage = muted(&[alert(1, Severity::High)], Postpone::Week);

    let (shown, postponed) = triage.split(
        vec![alert(1, Severity::High), alert(2, Severity::High)],
        NOW,
    );
    assert_eq!(shown, [alert(2, Severity::High)]);
    assert_eq!(postponed.len(), 1);
    assert_eq!(postponed[0].until, Some(later(7 * DAY)));

    triage.restore(&[alert(1, Severity::High).key()]);
    assert!(!hidden(&triage, alert(1, Severity::High), 1));
}

#[test]
fn does_not_grow_without_limit_and_forgets_what_expired() {
    let deployments: Vec<InboxItem> = (0..=MAX_MUTES)
        .map(|id| InboxItem::FailedDeployment {
            repo: repo(),
            deployment_id: DeploymentId(id as u64),
            environment: "test".to_owned(),
            url: url(),
            created_at: NOW,
        })
        .collect();
    let mut triage = muted(&deployments, Postpone::Day);
    assert_eq!(triage.mutes.len(), MAX_MUTES);

    triage.prune(later(DAY));

    assert_eq!(triage.mutes.len(), 0);
}

#[test]
fn forgets_what_is_excluded() {
    let mut triage = muted(&[alert(1, Severity::High)], Postpone::Week);
    triage.forget(|owner, repo| owner == "example-user" && repo == Some("sample"));
    assert_eq!(triage.mutes.len(), 0);
}
