//! La bandeja «Hoy». Se calcula; no se guarda.

use std::collections::HashMap;

use crate::account::{Account, TokenIssue};
use crate::alert::{Alert, AlertKind, AlertState, Severity};
use crate::ci::{Run, RunStatus, broken_since, latest_default_branch_runs};
use crate::deployment::{Deployment, failed_deployments};
use crate::expiry::{Date, Expiration, ExpiryStatus};
use crate::id::{AccountId, DeploymentId, RepoId, RunId};
use crate::labels::LabelRules;
use crate::link::GitHubUrl;
use crate::pull_request::PullRequest;
use crate::repo::Repo;
use crate::time::Timestamp;

/// El orden de declaración es el orden fijo de la bandeja.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    LeakedSecret,
    CriticalAlert,
    BrokenDefaultBranch,
    FailedDeployment,
    HighAlert,
    GreenPullRequest,
    Token,
}

impl Priority {
    /// Todas, en el orden fijo de la bandeja.
    pub const ALL: [Self; 7] = [
        Self::LeakedSecret,
        Self::CriticalAlert,
        Self::BrokenDefaultBranch,
        Self::FailedDeployment,
        Self::HighAlert,
        Self::GreenPullRequest,
        Self::Token,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRef {
    pub id: RepoId,
    pub owner: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxItem {
    LeakedSecret {
        repo: RepoRef,
        number: u32,
        secret_type: String,
        /// Archivo y línea: solo para verlos en la aplicación y la CLI; ni avisos, ni asistente, ni nota.
        path: Option<String>,
        line: Option<u32>,
        url: GitHubUrl,
        created_at: Timestamp,
    },
    /// Alerta de dependencias crítica o alta.
    DependencyAlert {
        repo: RepoRef,
        number: u32,
        severity: Severity,
        summary: String,
        package: String,
        url: GitHubUrl,
        created_at: Timestamp,
    },
    BrokenDefaultBranch {
        repo: RepoRef,
        run_id: RunId,
        workflow: String,
        branch: String,
        url: GitHubUrl,
        /// Primera ejecución fallida de la racha actual; `None` si no se sabe dónde empezó.
        broken_since: Option<Timestamp>,
        /// Inicio de la última ejecución fallida, la que se enlaza.
        last_failed_at: Option<Timestamp>,
    },
    FailedDeployment {
        repo: RepoRef,
        deployment_id: DeploymentId,
        environment: String,
        url: GitHubUrl,
        created_at: Timestamp,
    },
    GreenPullRequest {
        repo: RepoRef,
        number: u32,
        title: String,
        /// Último commit: si cambia, es otra cosa la que se revisa.
        sha: String,
        url: GitHubUrl,
        /// Cuándo se abrió el PR.
        created_at: Option<Timestamp>,
    },
    Token {
        account_id: AccountId,
        owner: String,
        issue: TokenIssue,
        url: GitHubUrl,
    },
    /// Algo apuntado por la persona que caduca pronto o ya caducó. Va con los avisos de token.
    Expiration {
        id: u32,
        name: String,
        renew_at: String,
        date: Date,
        /// Negativo si ya pasó.
        days_left: i64,
    },
}

impl InboxItem {
    #[must_use]
    pub fn priority(&self) -> Priority {
        match self {
            Self::LeakedSecret { .. } => Priority::LeakedSecret,
            Self::DependencyAlert {
                severity: Severity::Critical,
                ..
            } => Priority::CriticalAlert,
            Self::DependencyAlert { .. } => Priority::HighAlert,
            Self::BrokenDefaultBranch { .. } => Priority::BrokenDefaultBranch,
            Self::FailedDeployment { .. } => Priority::FailedDeployment,
            Self::GreenPullRequest { .. } => Priority::GreenPullRequest,
            Self::Token { .. } | Self::Expiration { .. } => Priority::Token,
        }
    }

    /// El repositorio del que es; `None` si es de una cuenta.
    #[must_use]
    pub fn repo(&self) -> Option<&RepoRef> {
        match self {
            Self::LeakedSecret { repo, .. }
            | Self::DependencyAlert { repo, .. }
            | Self::BrokenDefaultBranch { repo, .. }
            | Self::FailedDeployment { repo, .. }
            | Self::GreenPullRequest { repo, .. } => Some(repo),
            Self::Token { .. } | Self::Expiration { .. } => None,
        }
    }

    /// Orden estable dentro de una misma prioridad: propietario, repositorio y número.
    fn sort_key(&self) -> (Priority, &str, &str, u64) {
        let (repo, number) = match self {
            Self::LeakedSecret { repo, number, .. }
            | Self::DependencyAlert { repo, number, .. }
            | Self::GreenPullRequest { repo, number, .. } => (repo, u64::from(*number)),
            Self::BrokenDefaultBranch { repo, run_id, .. } => (repo, run_id.0),
            Self::FailedDeployment {
                repo,
                deployment_id,
                ..
            } => (repo, deployment_id.0),
            Self::Token {
                owner, account_id, ..
            } => return (self.priority(), owner, "", account_id.0),
            Self::Expiration { name, id, .. } => {
                return (self.priority(), "", name, u64::from(*id));
            }
        };
        (self.priority(), &repo.owner, &repo.name, number)
    }
}

/// Todo lo que la bandeja necesita, tal como está en la caché.
#[derive(Debug, Clone, Copy, Default)]
pub struct InboxSources<'a> {
    pub accounts: &'a [Account],
    pub repos: &'a [Repo],
    pub alerts: &'a [Alert],
    pub pull_requests: &'a [PullRequest],
    pub runs: &'a [Run],
    pub deployments: &'a [Deployment],
}

type Repos<'a> = HashMap<RepoId, &'a Repo>;

/// Lo apuntado que toca avisar el día `today`.
#[must_use]
pub fn expiration_items(entries: &[Expiration], today: Date) -> Vec<InboxItem> {
    entries
        .iter()
        .filter_map(|entry| {
            let days_left = entry.date.days_from(today);
            (ExpiryStatus::of(days_left, entry.notice_days) != ExpiryStatus::Later).then(|| {
                InboxItem::Expiration {
                    id: entry.id,
                    name: entry.name.clone(),
                    renew_at: entry.renew_at.clone(),
                    date: entry.date,
                    days_left,
                }
            })
        })
        .collect()
}

/// Deja la bandeja en su orden fijo.
pub fn sort(items: &mut [InboxItem]) {
    items.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
}

/// Construye la bandeja en su orden fijo. Lo excluido y lo de repositorios desconocidos no sale.
#[must_use]
pub fn today(sources: &InboxSources<'_>, rules: &LabelRules, now: Timestamp) -> Vec<InboxItem> {
    let repos: Repos<'_> = sources
        .repos
        .iter()
        .filter(|repo| !rules.is_excluded(&repo.owner, &repo.name))
        .map(|repo| (repo.id, repo))
        .collect();

    let mut items: Vec<InboxItem> = alert_items(sources.alerts, &repos)
        .chain(ci_and_pull_request_items(sources, &repos))
        .chain(deployment_items(sources.deployments, &repos))
        .chain(token_items(sources.accounts, rules, now))
        .collect();
    items.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    items
}

fn repo_ref(repo: &Repo) -> RepoRef {
    RepoRef {
        id: repo.id,
        owner: repo.owner.clone(),
        name: repo.name.clone(),
    }
}

fn alert_items<'a>(
    alerts: &'a [Alert],
    repos: &'a Repos<'a>,
) -> impl Iterator<Item = InboxItem> + 'a {
    alerts
        .iter()
        .filter(|alert| alert.state == AlertState::Open)
        .filter_map(|alert| {
            let repo = repos.get(&alert.repo_id)?;
            match &alert.kind {
                AlertKind::SecretScanning {
                    secret_type,
                    path,
                    line,
                } => Some(InboxItem::LeakedSecret {
                    repo: repo_ref(repo),
                    number: alert.number,
                    secret_type: secret_type.clone(),
                    path: path.clone(),
                    line: *line,
                    url: alert.url.clone(),
                    created_at: alert.created_at,
                }),
                AlertKind::Dependabot {
                    severity,
                    summary,
                    package,
                } if *severity >= Severity::High => Some(InboxItem::DependencyAlert {
                    repo: repo_ref(repo),
                    number: alert.number,
                    severity: *severity,
                    summary: summary.clone(),
                    package: package.clone(),
                    url: alert.url.clone(),
                    created_at: alert.created_at,
                }),
                AlertKind::Dependabot { .. } => None,
            }
        })
}

fn ci_and_pull_request_items(
    sources: &InboxSources<'_>,
    repos: &Repos<'_>,
) -> impl Iterator<Item = InboxItem> {
    // Se agrupan una vez para no recorrer todas las ejecuciones por cada repositorio y PR.
    let mut runs: HashMap<RepoId, Vec<&Run>> = HashMap::new();
    for run in sources.runs {
        runs.entry(run.repo_id).or_default().push(run);
    }
    let runs_of = |id: RepoId| runs.get(&id).into_iter().flatten().copied();

    let mut items = Vec::new();
    for repo in repos.values() {
        for run in latest_default_branch_runs(repo, runs_of(repo.id)) {
            if matches!(run.status, RunStatus::Completed(conclusion) if conclusion.is_broken()) {
                items.push(InboxItem::BrokenDefaultBranch {
                    repo: repo_ref(repo),
                    run_id: run.id,
                    workflow: run.workflow.clone(),
                    branch: run.branch.clone(),
                    url: run.url.clone(),
                    broken_since: broken_since(repo, runs_of(repo.id), &run.workflow),
                    last_failed_at: run.started_at,
                });
            }
        }
    }
    for pull_request in sources.pull_requests {
        let Some(repo) = repos.get(&pull_request.repo_id) else {
            continue;
        };
        if pull_request.is_green(runs_of(repo.id)) {
            items.push(InboxItem::GreenPullRequest {
                repo: repo_ref(repo),
                number: pull_request.number,
                title: pull_request.title.clone(),
                sha: pull_request.sha.clone(),
                url: pull_request.url.clone(),
                created_at: pull_request.created_at,
            });
        }
    }
    items.into_iter()
}

fn deployment_items<'a>(
    deployments: &'a [Deployment],
    repos: &'a Repos<'a>,
) -> impl Iterator<Item = InboxItem> + 'a {
    failed_deployments(deployments)
        .into_iter()
        .filter_map(|deployment| {
            let repo = repos.get(&deployment.repo_id)?;
            Some(InboxItem::FailedDeployment {
                repo: repo_ref(repo),
                deployment_id: deployment.id,
                environment: deployment.environment.clone(),
                url: deployment.url.clone(),
                created_at: deployment.created_at,
            })
        })
}

fn token_items<'a>(
    accounts: &'a [Account],
    rules: &'a LabelRules,
    now: Timestamp,
) -> impl Iterator<Item = InboxItem> + 'a {
    accounts
        .iter()
        .filter(|account| !rules.is_owner_excluded(&account.owner))
        .filter_map(move |account| {
            Some(InboxItem::Token {
                account_id: account.id,
                owner: account.owner.clone(),
                issue: account.token_issue(now)?,
                url: GitHubUrl::token_settings(),
            })
        })
}
