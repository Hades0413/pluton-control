//! Orden de «Hoy», «todo bien» y color del icono.

use std::time::Duration;

use crate::fixtures::{
    NOW, account, dependency_alert, deployment, pull_request, repo, run, secret_alert,
};
use pluton_domain::access::AccessState;
use pluton_domain::alert::{AlertState, Severity};
use pluton_domain::ci::Conclusion;
use pluton_domain::deployment::DeploymentState;
use pluton_domain::id::AccountId;
use pluton_domain::inbox::{InboxItem, InboxSources, Priority, today};
use pluton_domain::labels::{LabelRules, Scope};
use pluton_domain::status::{IconColor, all_good, icon_color};
use pluton_domain::sync::{Resource, SyncState};

const MAX_AGE: Duration = Duration::from_secs(3600);

fn synced(ok: bool) -> Vec<SyncState> {
    vec![SyncState {
        account_id: AccountId(1),
        resource: Resource::Repos,
        last_ok: ok.then_some(NOW),
        last_error: None,
    }]
}

#[test]
fn keeps_the_fixed_order() {
    let accounts = [account(1, AccessState::PendingApproval)];
    let repos = [repo(1, "sample")];
    let alerts = [
        dependency_alert(4, 1, Severity::High),
        dependency_alert(3, 1, Severity::Critical),
        dependency_alert(5, 1, Severity::Medium),
        secret_alert(1, 1),
    ];
    let pull_requests = [pull_request(7, 1, "green")];
    let mut green = run(2, 1, Conclusion::Success);
    green.sha = "green".to_owned();
    green.branch = "feature/sample".to_owned();
    let runs = [run(1, 1, Conclusion::Failure), green];
    let deployments = [deployment(1, 1, DeploymentState::Error)];

    let items = today(
        &InboxSources {
            accounts: &accounts,
            repos: &repos,
            alerts: &alerts,
            pull_requests: &pull_requests,
            runs: &runs,
            deployments: &deployments,
        },
        &LabelRules::default(),
        NOW,
    );

    let order: Vec<Priority> = items.iter().map(InboxItem::priority).collect();
    assert_eq!(
        order,
        [
            Priority::LeakedSecret,
            Priority::CriticalAlert,
            Priority::BrokenDefaultBranch,
            Priority::FailedDeployment,
            Priority::HighAlert,
            Priority::GreenPullRequest,
            Priority::Token,
        ]
    );
}

#[test]
fn ties_are_ordered_by_repository_and_number() {
    let repos = [repo(2, "beta"), repo(1, "alpha")];
    let alerts = [secret_alert(1, 2), secret_alert(9, 1), secret_alert(2, 1)];
    let accounts = [
        account(2, AccessState::PendingApproval),
        account(1, AccessState::PendingApproval),
    ];

    let items = today(
        &InboxSources {
            accounts: &accounts,
            repos: &repos,
            alerts: &alerts,
            ..InboxSources::default()
        },
        &LabelRules::default(),
        NOW,
    );

    let found: Vec<(String, u64)> = items
        .iter()
        .map(|item| match item {
            InboxItem::LeakedSecret { repo, number, .. } => (repo.name.clone(), u64::from(*number)),
            InboxItem::Token {
                owner, account_id, ..
            } => (owner.clone(), account_id.0),
            _ => unreachable!("only secrets and tokens were given"),
        })
        .collect();
    let expected = [
        ("alpha", 2),
        ("alpha", 9),
        ("beta", 1),
        ("owner-1", 1),
        ("owner-2", 2),
    ];
    assert_eq!(found, expected.map(|(name, n)| (name.to_owned(), n)));
}

#[test]
fn skips_closed_excluded_and_unknown() {
    let repos = [repo(1, "hidden"), repo(2, "shown")];
    let mut fixed = secret_alert(1, 2);
    fixed.state = AlertState::Fixed;
    let alerts = [secret_alert(2, 1), fixed, secret_alert(3, 99)];
    let pull_requests = [pull_request(1, 99, "abc")];
    let deployments = [deployment(1, 1, DeploymentState::Failure)];
    let accounts = [account(5, AccessState::PendingApproval)];
    let rules = LabelRules {
        labels: vec![],
        excluded: vec![
            Scope::Repo {
                owner: "example-user".to_owned(),
                name: "hidden".to_owned(),
            },
            Scope::Owner("owner-5".to_owned()),
        ],
    };

    let items = today(
        &InboxSources {
            accounts: &accounts,
            repos: &repos,
            alerts: &alerts,
            pull_requests: &pull_requests,
            runs: &[run(1, 1, Conclusion::Failure)],
            deployments: &deployments,
        },
        &rules,
        NOW,
    );

    assert!(items.is_empty(), "{items:?}");
}

#[test]
fn all_good_needs_every_source_to_have_succeeded() {
    let mut sources = synced(true);
    assert!(all_good(&[], &sources));

    sources.extend(synced(false));
    assert!(!all_good(&[], &sources));
    assert!(!all_good(&[], &[]));

    let items = today(
        &InboxSources {
            accounts: &[account(1, AccessState::PendingApproval)],
            ..InboxSources::default()
        },
        &LabelRules::default(),
        NOW,
    );
    assert!(!all_good(&items, &synced(true)));
}

#[test]
fn picks_the_icon_color() {
    let repos = [repo(1, "sample")];
    let color = |alerts: &[_], runs: &[_], sources: &[SyncState]| {
        let items = today(
            &InboxSources {
                repos: &repos,
                alerts,
                runs,
                ..InboxSources::default()
            },
            &LabelRules::default(),
            NOW,
        );
        icon_color(&items, sources, NOW, MAX_AGE)
    };
    let fresh = synced(true);

    assert_eq!(color(&[], &[], &fresh), IconColor::Green);
    assert_eq!(color(&[], &[], &synced(false)), IconColor::Yellow);
    assert_eq!(color(&[], &[], &[]), IconColor::Yellow);
    let high = [dependency_alert(1, 1, Severity::High)];
    assert_eq!(color(&high, &[], &fresh), IconColor::Yellow);
    let critical = [dependency_alert(1, 1, Severity::Critical)];
    assert_eq!(color(&critical, &[], &fresh), IconColor::Red);
    assert_eq!(color(&[secret_alert(1, 1)], &[], &fresh), IconColor::Red);
    let broken = [run(1, 1, Conclusion::TimedOut)];
    assert_eq!(color(&[], &broken, &synced(false)), IconColor::Red);
}
