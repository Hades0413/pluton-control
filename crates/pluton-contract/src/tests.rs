use std::time::Duration;

use pluton_domain::AppInfo;
use pluton_domain::access::{AccessState, Availability};
use pluton_domain::account::{Account, OwnerType, TokenIssue};
use pluton_domain::ci::{Conclusion, Job, Run, RunStatus, RunnerOrigin, Step};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::id::{AccountId, DeploymentId, JobId, PullRequestId, RepoId, RunId};
use pluton_domain::inbox::{InboxItem, RepoRef};
use pluton_domain::labels::{Label, LabelRules, Scope};
use pluton_domain::link::GitHubUrl;
use pluton_domain::log::{LogTail, StepLog};
use pluton_domain::preferences::HiddenOwners;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::repo::{AlertCounts, CiStatus, Repo, RepoFreshness, RepoHealth, Visibility};
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use serde_json::{Value, json};

use super::*;

/// Por encima de 2^53: como `number` en TypeScript perdería precisión.
const BIG: u64 = 9_007_199_254_740_993;
const BIG_TEXT: &str = "9007199254740993";

fn to_json(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

fn url() -> GitHubUrl {
    GitHubUrl::token_settings()
}

fn repo_ref() -> RepoRef {
    RepoRef {
        id: RepoId(BIG),
        owner: "example-user".to_owned(),
        name: "sample".to_owned(),
    }
}

#[test]
fn serializes_with_the_field_names_the_ui_expects() {
    let dto = AppInfoDto::from(AppInfo::new("name", "1.2.3"));

    let json = serde_json::to_string(&dto).unwrap();

    assert_eq!(json, r#"{"name":"name","version":"1.2.3"}"#);
}

#[test]
fn an_account_has_no_room_for_a_token_and_keeps_big_ids_exact() {
    let account = Account {
        id: AccountId(BIG),
        owner: "example-org".to_owned(),
        owner_type: OwnerType::Organization,
        expires_at: Some(Timestamp(5)),
        access: AccessState::PendingApproval,
    };
    let hidden = HiddenOwners(vec!["Example-Org".to_owned()]);
    let dto = AccountDto::new(account, &hidden);

    assert_eq!(
        to_json(&dto),
        json!({"id": BIG_TEXT, "owner": "example-org", "ownerType": "organization",
               "expiresAt": 5, "access": "pendingApproval", "hidden": true})
    );
}

#[test]
fn a_leaked_secret_carries_its_type_and_place_but_never_its_value() {
    let dto = InboxItemDto::from(InboxItem::LeakedSecret {
        repo: repo_ref(),
        number: 1,
        secret_type: "Sample token type".to_owned(),
        path: Some("config/example.env".to_owned()),
        line: Some(3),
        url: url(),
        created_at: Timestamp(7),
    });

    assert_eq!(
        to_json(&dto),
        json!({"kind": "leakedSecret", "key": "secret:9007199254740993:1",
               "repo": {"id": BIG_TEXT, "owner": "example-user", "name": "sample"},
               "number": 1, "secretType": "Sample token type", "path": "config/example.env", "line": 3,
               "url": url().as_str(), "createdAt": 7})
    );
}

#[test]
fn converts_every_kind_of_inbox_item() {
    let items = vec![
        InboxItem::DependencyAlert {
            repo: repo_ref(),
            number: 2,
            severity: pluton_domain::alert::Severity::Critical,
            summary: "sample".to_owned(),
            package: "example".to_owned(),
            url: url(),
            created_at: Timestamp(1),
        },
        InboxItem::BrokenDefaultBranch {
            repo: repo_ref(),
            run_id: RunId(BIG),
            workflow: "build".to_owned(),
            branch: "main".to_owned(),
            url: url(),
            broken_since: Some(Timestamp(1)),
            last_failed_at: Some(Timestamp(2)),
        },
        InboxItem::FailedDeployment {
            repo: repo_ref(),
            deployment_id: DeploymentId(BIG),
            environment: "production".to_owned(),
            url: url(),
            created_at: Timestamp(1),
        },
        InboxItem::GreenPullRequest {
            sha: "abc".to_owned(),
            repo: repo_ref(),
            number: 3,
            title: "sample".to_owned(),
            url: url(),
            created_at: None,
        },
        InboxItem::Token {
            account_id: AccountId(BIG),
            owner: "example-user".to_owned(),
            issue: TokenIssue::Expiring {
                expires_at: Timestamp(9),
            },
            url: url(),
        },
    ];

    let json = to_json(&TodayDto::new(
        items,
        &[],
        Timestamp(0),
        Duration::from_mins(1),
    ));

    assert_eq!(json["allGood"], false);
    assert_eq!(json["icon"], "red");
    assert_eq!(
        json["priorities"],
        json!([
            {"priority": "leakedSecret", "count": 0}, {"priority": "criticalAlert", "count": 1},
            {"priority": "brokenDefaultBranch", "count": 1}, {"priority": "failedDeployment", "count": 1},
            {"priority": "highAlert", "count": 0}, {"priority": "greenPullRequest", "count": 1},
            {"priority": "token", "count": 1}
        ])
    );
    assert_eq!(json["items"][0]["severity"], "critical");
    assert_eq!(json["items"][1]["runId"], BIG_TEXT);
    assert_eq!(json["items"][2]["deploymentId"], BIG_TEXT);
    assert_eq!(json["items"][3]["kind"], "greenPullRequest");
    assert_eq!(json["items"][4]["accountId"], BIG_TEXT);
    assert_eq!(
        json["items"][4]["issue"],
        json!({"kind": "expiring", "expiresAt": 9})
    );
    assert_eq!(
        to_json(&TokenIssueDto::from(TokenIssue::PendingApproval)),
        json!({"kind": "pendingApproval"})
    );
}

#[test]
fn keeps_unknown_apart_from_zero() {
    let dto = RepoHealthDto::from(RepoHealth {
        repo_id: RepoId(BIG),
        dependabot: Availability::Known(AlertCounts::default()),
        secrets: Availability::NoPermission,
        open_pull_requests: Availability::Unavailable,
        default_branch_ci: Availability::<CiStatus>::NotSynced,
        updated: RepoFreshness {
            repo: Some(Timestamp(1)),
            dependabot: Some(Timestamp(2)),
            runs: Some(Timestamp(3)),
            ..RepoFreshness::default()
        },
    });

    assert_eq!(
        to_json(&dto),
        json!({"repoId": BIG_TEXT,
               "dependabot": {"state": "known", "value": {"low": 0, "medium": 0, "high": 0, "critical": 0}},
               "secrets": {"state": "noPermission"},
               "openPullRequests": {"state": "unavailable"},
               "defaultBranchCi": {"state": "notSynced"},
               "updated": {"repo": 1, "dependabot": 2, "secrets": null, "pullRequests": null, "runs": 3,
                           "deployments": null}})
    );
}

#[test]
fn a_repo_shows_its_labels_and_what_they_imply() {
    let rules = LabelRules {
        labels: vec![(Scope::Owner("example-org".to_owned()), Label::Work)],
        excluded: vec![],
    };
    let repo = Repo {
        id: RepoId(BIG),
        account_id: AccountId(1),
        owner: "example-org".to_owned(),
        name: "sample".to_owned(),
        visibility: Visibility::Internal,
        default_branch: "main".to_owned(),
        archived: false,
        fork: false,
        last_activity: Some(Timestamp(3)),
    };

    let json = to_json(&RepoDto::new(repo, &rules));

    assert_eq!(json["labels"], json!(["work"]));
    assert_eq!(
        json["policy"],
        json!({"readOnly": true, "aiExcluded": true, "writesNeedOptIn": true})
    );
    assert_eq!(json["lastActivity"], 3);
    assert_eq!(json["url"], "https://github.com/example-org/sample");
}

#[test]
fn converts_runs_jobs_and_steps() {
    let run = Run {
        id: RunId(BIG),
        repo_id: RepoId(1),
        workflow: "build".to_owned(),
        title: String::new(),
        branch: "main".to_owned(),
        sha: "abc".to_owned(),
        event: "push".to_owned(),
        actor: "someone".to_owned(),
        status: RunStatus::InProgress,
        started_at: Some(Timestamp(0)),
        ended_at: None,
        url: url(),
    };
    let json = to_json(&RunDto::new(
        run,
        Some(Duration::from_secs(30)),
        Some(Timestamp(1999)),
        Timestamp(2000),
    ));
    assert_eq!(json["updatedAt"], 1999);
    assert_eq!(json["id"], BIG_TEXT);
    assert_eq!(json["status"], json!({"state": "inProgress"}));
    assert_eq!(json["elapsedSecs"], 2000);
    assert_eq!(json["estimatedSecs"], 30);
    assert_eq!(json["longRunning"], true);
    // El primer segundo en que ya pasa de 20 minutos.
    assert_eq!(json["longRunningAfter"], 1201);

    let job = Job {
        id: JobId(BIG),
        run_id: RunId(BIG),
        name: "test".to_owned(),
        origin: RunnerOrigin::SelfHosted,
        runner: None,
        status: RunStatus::Completed(Conclusion::TimedOut),
        started_at: None,
        ended_at: None,
        steps: vec![Step {
            number: 4,
            name: "compile".to_owned(),
            status: RunStatus::InProgress,
            started_at: None,
            ended_at: None,
        }],
    };
    let json = to_json(&JobDto::from(job));
    assert_eq!(json["runId"], BIG_TEXT);
    assert_eq!(json["origin"], "selfHosted");
    assert_eq!(
        json["status"],
        json!({"state": "completed", "conclusion": "timedOut"})
    );
    assert_eq!(json["currentStep"], 4);
    assert_eq!(json["steps"][0]["name"], "compile");
}

#[test]
fn converts_pull_requests_deployments_and_sync_state() {
    let pull_request = PullRequest {
        id: PullRequestId(BIG),
        repo_id: RepoId(1),
        number: 1,
        title: "sample".to_owned(),
        author: "someone".to_owned(),
        draft: false,
        branch: "feature/sample".to_owned(),
        sha: "abc".to_owned(),
        url: url(),
        created_at: None,
    };
    let json = to_json(&PullRequestDto::new(pull_request, true));
    assert_eq!(json["id"], BIG_TEXT);
    assert_eq!(json["green"], true);

    let deployment = Deployment {
        id: DeploymentId(BIG),
        repo_id: RepoId(1),
        environment: "production".to_owned(),
        version: "v1".to_owned(),
        state: DeploymentState::InProgress,
        created_at: Timestamp(1),
        actor: "someone".to_owned(),
        url: url(),
    };
    let json = to_json(&DeploymentDto::from(deployment));
    assert_eq!(json["id"], BIG_TEXT);
    assert_eq!(json["state"], "inProgress");

    let state = SyncState {
        account_id: AccountId(BIG),
        resource: Resource::SecretAlerts,
        last_ok: None,
        last_error: Some(SyncFailure {
            error: SyncError::RateLimited,
            at: Timestamp(8),
        }),
    };
    assert_eq!(
        to_json(&SyncStateDto::from(state)),
        json!({"accountId": BIG_TEXT, "resource": "secretAlerts", "lastOk": null,
               "lastError": {"error": "rateLimited", "at": 8}})
    );
}

#[test]
fn a_step_log_says_how_complete_it_is_and_hides_itself_when_debugged() {
    let log = StepLogDto::from(StepLog::Available {
        log: LogTail {
            text: "log-SENTINEL".to_owned(),
            truncated: true,
        },
        whole_job: false,
    });

    assert!(!format!("{log:?}").contains("SENTINEL"));
    assert_eq!(
        to_json(&log),
        json!({ "state": "available", "text": "log-SENTINEL", "truncated": true, "wholeJob": false })
    );
    assert_eq!(
        to_json(&StepLogDto::from(StepLog::NotYet)),
        json!({ "state": "notYet" })
    );
}

#[test]
fn deployments_keep_unknown_apart_from_none() {
    let dto = |environments| {
        to_json(&RepoDeploymentsDto::new(
            repo_ref().into(),
            environments,
            Some(Timestamp(5)),
        ))
    };

    assert_eq!(
        dto(Availability::Known(Vec::new()))["environments"]["value"],
        json!([])
    );
    assert_eq!(
        dto(Availability::NoPermission)["environments"]["state"],
        "noPermission"
    );
    assert_eq!(
        dto(Availability::Unavailable)["environments"]["state"],
        "unavailable"
    );
    assert_eq!(
        dto(Availability::NotSynced)["environments"]["state"],
        "notSynced"
    );
    assert_eq!(dto(Availability::NotSynced)["updatedAt"], 5);
}
