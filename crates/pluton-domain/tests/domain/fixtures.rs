//! Datos ficticios para las pruebas de reglas.

use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::{Alert, AlertKind, AlertState, Severity};
use pluton_domain::ci::{Conclusion, Run, RunStatus};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::id::{AccountId, DeploymentId, PullRequestId, RepoId, RunId};
use pluton_domain::link::GitHubUrl;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::time::Timestamp;

pub const NOW: Timestamp = Timestamp(10_000_000);

pub fn url() -> GitHubUrl {
    GitHubUrl::token_settings()
}

pub fn account(id: u64, access: AccessState) -> Account {
    Account {
        id: AccountId(id),
        owner: format!("owner-{id}"),
        owner_type: OwnerType::User,
        expires_at: None,
        access,
    }
}

pub fn repo(id: u64, name: &str) -> Repo {
    Repo {
        id: RepoId(id),
        account_id: AccountId(1),
        owner: "example-user".to_owned(),
        name: name.to_owned(),
        visibility: Visibility::Private,
        default_branch: "main".to_owned(),
        archived: false,
        fork: false,
        last_activity: None,
    }
}

pub fn run(id: u64, repo_id: u64, conclusion: Conclusion) -> Run {
    Run {
        id: RunId(id),
        repo_id: RepoId(repo_id),
        workflow: "build".to_owned(),
        title: String::new(),
        branch: "main".to_owned(),
        sha: "abc".to_owned(),
        event: "push".to_owned(),
        actor: "someone".to_owned(),
        status: RunStatus::Completed(conclusion),
        started_at: Some(Timestamp(id.cast_signed() * 1000)),
        ended_at: Some(Timestamp(id.cast_signed() * 1000 + 100)),
        url: url(),
    }
}

pub fn dependency_alert(number: u32, repo_id: u64, severity: Severity) -> Alert {
    Alert {
        repo_id: RepoId(repo_id),
        number,
        kind: AlertKind::Dependabot {
            severity,
            summary: "sample advisory".to_owned(),
            package: "example".to_owned(),
        },
        state: AlertState::Open,
        url: url(),
        created_at: NOW,
    }
}

pub fn secret_alert(number: u32, repo_id: u64) -> Alert {
    Alert {
        kind: AlertKind::SecretScanning {
            secret_type: "Sample token type".to_owned(),
            path: None,
            line: None,
        },
        ..dependency_alert(number, repo_id, Severity::Low)
    }
}

pub fn pull_request(number: u32, repo_id: u64, sha: &str) -> PullRequest {
    PullRequest {
        id: PullRequestId(u64::from(number)),
        repo_id: RepoId(repo_id),
        number,
        title: "sample change".to_owned(),
        author: "someone".to_owned(),
        draft: false,
        branch: "feature/sample".to_owned(),
        sha: sha.to_owned(),
        url: url(),
        created_at: None,
    }
}

pub fn deployment(id: u64, repo_id: u64, state: DeploymentState) -> Deployment {
    Deployment {
        id: DeploymentId(id),
        repo_id: RepoId(repo_id),
        environment: "production".to_owned(),
        version: "v1".to_owned(),
        state,
        created_at: Timestamp(id.cast_signed()),
        actor: "someone".to_owned(),
        url: url(),
    }
}
