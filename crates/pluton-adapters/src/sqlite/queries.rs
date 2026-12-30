//! El SQL y la traducción entre filas y dominio. `?1` y `?2` son siempre el usuario y el perfil.

use pluton_application::Context;
use pluton_application::ports::{
    CachedJobs, RepoDataState, RepoDataStatus, RepoFailure, RepoResource, RepoUpdate, RunActivity,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::{Alert, AlertKind, AlertState, Severity};
use pluton_domain::audit::AuditFacts;
use pluton_domain::ci::{Job, Run, RunStatus, RunnerOrigin, Step};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::id::{AccountId, DeploymentId, JobId, PullRequestId, RepoId, RunId};
use pluton_domain::link::GitHubUrl;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::{Checked, Release, UpdateRecord};
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use rusqlite::{Connection, Params, Row, params};

use super::audit;
use super::codes::{Code, corrupt};

/// A quién pertenecen las filas.
pub(super) struct Owner {
    user: String,
    profile: String,
}

impl From<&Context> for Owner {
    fn from(ctx: &Context) -> Self {
        Self {
            user: ctx.user.0.clone(),
            profile: ctx.profile.0.clone(),
        }
    }
}

macro_rules! queries {
    ($($name:ident = $sql:literal;)+) => {
        $(pub(super) const $name: &str = $sql;)+
        /// Todas, para revisar sus planes.
        #[cfg(test)]
        pub(super) const ALL: &[&str] = &[$($name),+];
    };
}

queries! {
    ACCOUNTS = "SELECT id, owner, owner_type, expires_at, access_state FROM account
        WHERE user = ?1 AND profile = ?2 ORDER BY id";
    SAVE_ACCOUNT = "INSERT INTO account VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT DO UPDATE SET owner = excluded.owner, owner_type = excluded.owner_type,
        expires_at = excluded.expires_at, access_state = excluded.access_state";
    UPDATE_ACCOUNT = "UPDATE account SET owner = ?4, owner_type = ?5, expires_at = ?6, access_state = ?7
        WHERE user = ?1 AND profile = ?2 AND id = ?3";
    DELETE_ACCOUNT = "DELETE FROM account WHERE user = ?1 AND profile = ?2 AND id = ?3";
    ACCOUNT_EXISTS = "SELECT EXISTS (SELECT 1 FROM account WHERE user = ?1 AND profile = ?2 AND id = ?3)";
    REPOS = "SELECT id, account_id, owner, name, visibility, default_branch, archived, last_activity, fork FROM repo
        WHERE user = ?1 AND profile = ?2 ORDER BY id";
    DROP_GONE_REPOS = "DELETE FROM repo WHERE user = ?1 AND profile = ?2 AND account_id = ?3
        AND id NOT IN (SELECT value FROM json_each(?4))";
    SAVE_REPO = "INSERT INTO repo VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ON CONFLICT DO UPDATE SET account_id = excluded.account_id, owner = excluded.owner, name = excluded.name,
        visibility = excluded.visibility, default_branch = excluded.default_branch, archived = excluded.archived,
        last_activity = excluded.last_activity, fork = excluded.fork WHERE (account_id, owner, name, visibility,
        default_branch, archived, last_activity, fork) IS NOT (excluded.account_id, excluded.owner, excluded.name,
        excluded.visibility, excluded.default_branch, excluded.archived, excluded.last_activity, excluded.fork)";
    AUDITS = "SELECT repo_id, checked_at, facts FROM repo_audit WHERE user = ?1 AND profile = ?2
        ORDER BY repo_id";
    SAVE_AUDIT = "INSERT INTO repo_audit VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT DO UPDATE SET checked_at = excluded.checked_at, facts = excluded.facts";
    REPO_EXISTS = "SELECT EXISTS (SELECT 1 FROM repo WHERE user = ?1 AND profile = ?2 AND id = ?3)";
    SAVE_REPO_DATA = "INSERT INTO repo_data VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        ON CONFLICT DO UPDATE SET state = excluded.state,
        updated_at = coalesce(excluded.updated_at, repo_data.updated_at)";
    REPO_DATA = "SELECT repo_id, resource, state, updated_at FROM repo_data
        WHERE user = ?1 AND profile = ?2 ORDER BY repo_id, resource";
    SAVE_REPO_FAILURE = "INSERT OR REPLACE INTO repo_failure VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
    CLEAR_REPO_FAILURE = "DELETE FROM repo_failure
        WHERE user = ?1 AND profile = ?2 AND repo_id = ?3 AND resource = ?4";
    REPO_FAILURES = "SELECT repo_id, resource, error, error_at FROM repo_failure
        WHERE user = ?1 AND profile = ?2 ORDER BY repo_id, resource";
    // Como las ejecuciones: casi siempre llega lo mismo que ya hay, y entonces no se escribe nada.
    DROP_GONE_ALERTS = "DELETE FROM alert WHERE user = ?1 AND profile = ?2 AND repo_id = ?3 AND kind = ?4
        AND number NOT IN (SELECT value FROM json_each(?5))";
    SAVE_ALERT = "INSERT INTO alert VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
        ON CONFLICT DO UPDATE SET severity = excluded.severity, state = excluded.state, summary = excluded.summary,
        url = excluded.url, created_at = excluded.created_at, package = excluded.package, path = excluded.path, line
        = excluded.line WHERE (severity, state, summary, url, created_at, package, path, line) IS NOT
        (excluded.severity, excluded.state, excluded.summary, excluded.url, excluded.created_at, excluded.package,
        excluded.path, excluded.line)";
    ALERTS = "SELECT repo_id, kind, number, severity, state, summary, url, created_at, package, path, line FROM alert
        WHERE user = ?1 AND profile = ?2 ORDER BY repo_id, kind, number";
    DROP_GONE_PULLS = "DELETE FROM pull_request WHERE user = ?1 AND profile = ?2 AND repo_id = ?3
        AND id NOT IN (SELECT value FROM json_each(?4))";
    SAVE_PULL = "INSERT INTO pull_request VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
        ON CONFLICT DO UPDATE SET number = excluded.number, title = excluded.title, author = excluded.author, draft
        = excluded.draft, branch = excluded.branch, sha = excluded.sha, url = excluded.url, created_at =
        excluded.created_at WHERE (number, title, author, draft, branch, sha, url, created_at) IS NOT
        (excluded.number, excluded.title, excluded.author, excluded.draft, excluded.branch, excluded.sha,
        excluded.url, excluded.created_at)";
    PULLS = "SELECT repo_id, id, number, title, author, draft, branch, sha, url, created_at FROM pull_request
        WHERE user = ?1 AND profile = ?2 ORDER BY repo_id, id";
    DROP_GONE_RUNS = "DELETE FROM run WHERE user = ?1 AND profile = ?2 AND repo_id = ?3
        AND id NOT IN (SELECT value FROM json_each(?4))";
    // No sustituye la fila: borraría en cascada los trabajos guardados. Sin cambios no escribe nada, que es lo normal
    // al sondear.
    SAVE_RUN = "INSERT INTO run VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, NULL, ?14)
        ON CONFLICT DO UPDATE SET repo_id = excluded.repo_id, workflow = excluded.workflow, branch = excluded.branch,
        sha = excluded.sha, event = excluded.event, actor = excluded.actor, status = excluded.status,
        started_at = excluded.started_at, ended_at = excluded.ended_at, url = excluded.url, title = excluded.title
        WHERE (repo_id, workflow, branch, sha, event, actor, status, started_at, ended_at, url, title)
        IS NOT (excluded.repo_id, excluded.workflow, excluded.branch, excluded.sha, excluded.event, excluded.actor,
        excluded.status, excluded.started_at, excluded.ended_at, excluded.url, excluded.title)";
    RUNS = "SELECT id, repo_id, workflow, branch, sha, event, actor, status, started_at, ended_at, url, title FROM run
        WHERE user = ?1 AND profile = ?2 ORDER BY id";
    // Los dos conjuntos se calculan una vez: preguntarlo fila a fila costaría tanto como leerlas todas.
    DECIDING_RUNS = "SELECT id, repo_id, workflow, branch, sha, event, actor, status, started_at, ended_at, url, title
        FROM run WHERE user = ?1 AND profile = ?2
        AND ((repo_id, branch) IN (SELECT id, default_branch FROM repo WHERE user = ?1 AND profile = ?2)
        OR (repo_id, sha) IN (SELECT repo_id, sha FROM pull_request WHERE user = ?1 AND profile = ?2))
        ORDER BY id";
    REPO_RUNS = "SELECT id, repo_id, workflow, branch, sha, event, actor, status, started_at, ended_at, url, title FROM run
        INDEXED BY run_by_repo WHERE user = ?1 AND profile = ?2 AND repo_id = ?3";
    RUN_ACTIVITY = "SELECT repo_id, max(status IN ('queued', 'in_progress')), max(started_at) FROM run
        WHERE user = ?1 AND profile = ?2 GROUP BY repo_id";
    RUN_EXISTS = "SELECT EXISTS (SELECT 1 FROM run WHERE user = ?1 AND profile = ?2 AND id = ?3)";
    DROP_JOBS = "DELETE FROM job WHERE user = ?1 AND profile = ?2 AND run_id = ?3";
    SAVE_JOB = "INSERT OR REPLACE INTO job VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)";
    SAVE_STEP = "INSERT OR REPLACE INTO step VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
    TOUCH_JOBS = "UPDATE run SET jobs_updated_at = ?4 WHERE user = ?1 AND profile = ?2 AND id = ?3";
    JOBS = "SELECT id, name, origin, runner, status, started_at, ended_at FROM job
        WHERE user = ?1 AND profile = ?2 AND run_id = ?3 ORDER BY id";
    STEPS = "SELECT number, name, status, started_at, ended_at FROM step
        WHERE user = ?1 AND profile = ?2 AND job_id = ?3 ORDER BY number";
    JOBS_UPDATED = "SELECT jobs_updated_at FROM run WHERE user = ?1 AND profile = ?2 AND id = ?3";
    DROP_GONE_DEPLOYMENTS = "DELETE FROM deployment WHERE user = ?1 AND profile = ?2 AND repo_id = ?3
        AND id NOT IN (SELECT value FROM json_each(?4))";
    SAVE_DEPLOYMENT = "INSERT INTO deployment VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
        ON CONFLICT DO UPDATE SET environment = excluded.environment, version = excluded.version, state =
        excluded.state, created_at = excluded.created_at, actor = excluded.actor, url = excluded.url WHERE
        (environment, version, state, created_at, actor, url) IS NOT (excluded.environment, excluded.version,
        excluded.state, excluded.created_at, excluded.actor, excluded.url)";
    DEPLOYMENTS = "SELECT repo_id, id, environment, version, state, created_at, actor, url FROM deployment
        WHERE user = ?1 AND profile = ?2 ORDER BY repo_id, id";
    UPDATE_RECORD = "SELECT attempted_at, checked_at, version, published_at, notes, notes_truncated, url
        FROM update_check WHERE user = ?1 AND profile = ?2";
    SAVE_UPDATE_RECORD = "INSERT OR REPLACE INTO update_check VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
    SAVE_SYNC_STATE = "INSERT OR REPLACE INTO sync_state VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
    SYNC_STATES = "SELECT account_id, resource, last_ok, error, error_at FROM sync_state
        WHERE user = ?1 AND profile = ?2 ORDER BY account_id, resource";
}

const DEPENDABOT: &str = "dependabot";
const SECRET: &str = "secret";

/// SQLite solo tiene enteros con signo: se conservan los 64 bits.
fn id(value: u64) -> i64 {
    value.cast_signed()
}

fn read_id(row: &Row<'_>, column: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(column).map(i64::cast_unsigned)
}

fn time(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Timestamp>> {
    Ok(row.get::<_, Option<i64>>(column)?.map(Timestamp))
}

fn url(row: &Row<'_>, column: usize) -> rusqlite::Result<GitHubUrl> {
    GitHubUrl::parse(row.get_ref(column)?.as_str()?).map_err(|_| corrupt(column))
}

fn secs(at: Option<Timestamp>) -> Option<i64> {
    at.map(|at| at.0)
}

fn rows<T>(
    db: &Connection,
    sql: &str,
    params: impl Params,
    read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    db.prepare_cached(sql)?.query_map(params, read)?.collect()
}

fn execute(db: &Connection, sql: &str, params: impl Params) -> rusqlite::Result<()> {
    db.prepare_cached(sql)?.execute(params)?;
    Ok(())
}

fn exists(db: &Connection, sql: &str, owner: &Owner, key: u64) -> rusqlite::Result<bool> {
    db.prepare_cached(sql)?
        .query_row(params![owner.user, owner.profile, id(key)], |row| {
            row.get(0)
        })
}

/// Una lista de identificadores como parámetro de `json_each`.
fn json(ids: impl Iterator<Item = u64>) -> String {
    let ids: Vec<String> = ids.map(|value| id(value).to_string()).collect();
    format!("[{}]", ids.join(","))
}

pub(super) fn accounts(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<Account>> {
    rows(db, ACCOUNTS, params![owner.user, owner.profile], |row| {
        Ok(Account {
            id: AccountId(read_id(row, 0)?),
            owner: row.get(1)?,
            owner_type: OwnerType::read(row, 2)?,
            expires_at: time(row, 3)?,
            access: AccessState::read(row, 4)?,
        })
    })
}

fn write_account(
    db: &Connection,
    sql: &str,
    owner: &Owner,
    account: &Account,
) -> rusqlite::Result<()> {
    execute(
        db,
        sql,
        params![
            owner.user,
            owner.profile,
            id(account.id.0),
            account.owner,
            account.owner_type.code(),
            secs(account.expires_at),
            account.access.code(),
        ],
    )
}

pub(super) fn save_account(
    db: &Connection,
    owner: &Owner,
    account: &Account,
) -> rusqlite::Result<()> {
    write_account(db, SAVE_ACCOUNT, owner, account)
}

pub(super) fn update_account(
    db: &Connection,
    owner: &Owner,
    account: &Account,
) -> rusqlite::Result<()> {
    write_account(db, UPDATE_ACCOUNT, owner, account)
}

/// El resto de su caché se borra en cascada.
pub(super) fn delete_account(
    db: &Connection,
    owner: &Owner,
    account: AccountId,
) -> rusqlite::Result<()> {
    execute(
        db,
        DELETE_ACCOUNT,
        params![owner.user, owner.profile, id(account.0)],
    )
}

pub(super) fn repos(db: &rusqlite::Transaction<'_>, owner: &Owner) -> rusqlite::Result<Vec<Repo>> {
    rows(db, REPOS, params![owner.user, owner.profile], |row| {
        Ok(Repo {
            id: RepoId(read_id(row, 0)?),
            account_id: AccountId(read_id(row, 1)?),
            owner: row.get(2)?,
            name: row.get(3)?,
            visibility: Visibility::read(row, 4)?,
            default_branch: row.get(5)?,
            archived: row.get(6)?,
            last_activity: time(row, 7)?,
            fork: row.get(8)?,
        })
    })
}

pub(super) fn replace_repos(
    db: &Connection,
    owner: &Owner,
    account: AccountId,
    repos: &[Repo],
) -> rusqlite::Result<bool> {
    if !exists(db, ACCOUNT_EXISTS, owner, account.0)? {
        return Ok(false);
    }
    let kept = json(repos.iter().map(|repo| repo.id.0));
    let dropped = db.prepare_cached(DROP_GONE_REPOS)?.execute(params![
        owner.user,
        owner.profile,
        id(account.0),
        kept
    ])?;
    for repo in repos {
        execute(
            db,
            SAVE_REPO,
            params![
                owner.user,
                owner.profile,
                id(repo.id.0),
                id(account.0),
                repo.owner,
                repo.name,
                repo.visibility.code(),
                repo.default_branch,
                repo.archived,
                secs(repo.last_activity),
                repo.fork,
            ],
        )?;
    }
    Ok(dropped > 0)
}

fn save_alerts(
    db: &Connection,
    owner: &Owner,
    repo: RepoId,
    kind: &str,
    alerts: &[Alert],
) -> rusqlite::Result<()> {
    let kept = json(alerts.iter().map(|alert| alert.number.into()));
    execute(
        db,
        DROP_GONE_ALERTS,
        params![owner.user, owner.profile, id(repo.0), kind, kept],
    )?;
    for alert in alerts {
        let (severity, summary, package, path, line) = match &alert.kind {
            AlertKind::Dependabot {
                severity,
                summary,
                package,
            } => (Some(severity.code()), summary, package.as_str(), None, None),
            AlertKind::SecretScanning {
                secret_type,
                path,
                line,
            } => (None, secret_type, "", path.as_deref(), *line),
        };
        execute(
            db,
            SAVE_ALERT,
            params![
                owner.user,
                owner.profile,
                id(repo.0),
                kind,
                alert.number,
                severity,
                alert.state.code(),
                summary,
                alert.url.as_str(),
                alert.created_at.0,
                package,
                path,
                line,
            ],
        )?;
    }
    Ok(())
}

fn save_pulls(
    db: &Connection,
    owner: &Owner,
    repo: RepoId,
    pulls: &[PullRequest],
) -> rusqlite::Result<()> {
    let kept = json(pulls.iter().map(|pull| pull.id.0));
    execute(
        db,
        DROP_GONE_PULLS,
        params![owner.user, owner.profile, id(repo.0), kept],
    )?;
    for pull in pulls {
        execute(
            db,
            SAVE_PULL,
            params![
                owner.user,
                owner.profile,
                id(repo.0),
                id(pull.id.0),
                pull.number,
                pull.title,
                pull.author,
                pull.draft,
                pull.branch,
                pull.sha,
                pull.url.as_str(),
                secs(pull.created_at),
            ],
        )?;
    }
    Ok(())
}

fn save_runs(db: &Connection, owner: &Owner, repo: RepoId, runs: &[Run]) -> rusqlite::Result<()> {
    let kept = json(runs.iter().map(|run| run.id.0));
    execute(
        db,
        DROP_GONE_RUNS,
        params![owner.user, owner.profile, id(repo.0), kept],
    )?;
    for run in runs {
        execute(
            db,
            SAVE_RUN,
            params![
                owner.user,
                owner.profile,
                id(run.id.0),
                id(repo.0),
                run.workflow,
                run.branch,
                run.sha,
                run.event,
                run.actor,
                run.status.code(),
                secs(run.started_at),
                secs(run.ended_at),
                run.url.as_str(),
                run.title,
            ],
        )?;
    }
    Ok(())
}

fn save_deployments(
    db: &Connection,
    owner: &Owner,
    repo: RepoId,
    deployments: &[Deployment],
) -> rusqlite::Result<()> {
    let kept = json(deployments.iter().map(|deployment| deployment.id.0));
    execute(
        db,
        DROP_GONE_DEPLOYMENTS,
        params![owner.user, owner.profile, id(repo.0), kept],
    )?;
    for deployment in deployments {
        execute(
            db,
            SAVE_DEPLOYMENT,
            params![
                owner.user,
                owner.profile,
                id(repo.0),
                id(deployment.id.0),
                deployment.environment,
                deployment.version,
                deployment.state.code(),
                deployment.created_at.0,
                deployment.actor,
                deployment.url.as_str(),
            ],
        )?;
    }
    Ok(())
}

pub(super) fn save_repo_data(
    db: &Connection,
    owner: &Owner,
    repo: RepoId,
    update: &RepoUpdate,
    at: Timestamp,
) -> rusqlite::Result<()> {
    if !exists(db, REPO_EXISTS, owner, repo.0)? {
        return Ok(());
    }
    let (resource, state) = match update {
        RepoUpdate::DependabotAlerts(_) => (RepoResource::DependabotAlerts, RepoDataState::Synced),
        RepoUpdate::SecretAlerts(_) => (RepoResource::SecretAlerts, RepoDataState::Synced),
        RepoUpdate::PullRequests(_) => (RepoResource::PullRequests, RepoDataState::Synced),
        RepoUpdate::Runs(_) => (RepoResource::Runs, RepoDataState::Synced),
        RepoUpdate::Deployments(_) => (RepoResource::Deployments, RepoDataState::Synced),
        RepoUpdate::NoPermission(resource) => (*resource, RepoDataState::NoPermission),
        RepoUpdate::Unavailable(resource) => (*resource, RepoDataState::Unavailable),
    };
    let updated_at = (state != RepoDataState::NoPermission).then_some(at.0);
    execute(
        db,
        SAVE_REPO_DATA,
        params![
            owner.user,
            owner.profile,
            id(repo.0),
            resource.code(),
            state.code(),
            updated_at
        ],
    )?;
    if state != RepoDataState::NoPermission {
        execute(
            db,
            CLEAR_REPO_FAILURE,
            params![owner.user, owner.profile, id(repo.0), resource.code()],
        )?;
    }
    match update {
        RepoUpdate::DependabotAlerts(alerts) => save_alerts(db, owner, repo, DEPENDABOT, alerts),
        RepoUpdate::SecretAlerts(alerts) => save_alerts(db, owner, repo, SECRET, alerts),
        RepoUpdate::PullRequests(pulls) => save_pulls(db, owner, repo, pulls),
        RepoUpdate::Runs(runs) => save_runs(db, owner, repo, runs),
        RepoUpdate::Deployments(deployments) => save_deployments(db, owner, repo, deployments),
        RepoUpdate::NoPermission(_) => Ok(()),
        RepoUpdate::Unavailable(resource) => match resource {
            RepoResource::DependabotAlerts => save_alerts(db, owner, repo, DEPENDABOT, &[]),
            RepoResource::SecretAlerts => save_alerts(db, owner, repo, SECRET, &[]),
            RepoResource::PullRequests => save_pulls(db, owner, repo, &[]),
            RepoResource::Runs => save_runs(db, owner, repo, &[]),
            RepoResource::Deployments => save_deployments(db, owner, repo, &[]),
        },
    }
}

pub(super) fn repo_data_states(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<RepoDataStatus>> {
    rows(db, REPO_DATA, params![owner.user, owner.profile], |row| {
        Ok(RepoDataStatus {
            repo: RepoId(read_id(row, 0)?),
            resource: RepoResource::read(row, 1)?,
            state: RepoDataState::read(row, 2)?,
            updated_at: time(row, 3)?,
        })
    })
}

pub(super) fn audit_facts(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<(RepoId, AuditFacts)>> {
    let found = rows(db, AUDITS, params![owner.user, owner.profile], |row| {
        let repo = RepoId(read_id(row, 0)?);
        let checked_at = Timestamp(row.get(1)?);
        Ok((repo, audit::decode(row.get_ref(2)?.as_str()?, checked_at)))
    })?;
    // Lo que no se entienda se vuelve a mirar.
    Ok(found
        .into_iter()
        .filter_map(|(repo, facts)| Some((repo, facts?)))
        .collect())
}

pub(super) fn save_audit_facts(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
    repo: RepoId,
    facts: &AuditFacts,
) -> rusqlite::Result<()> {
    let exists: bool = db
        .prepare_cached(REPO_EXISTS)?
        .query_row(params![owner.user, owner.profile, id(repo.0)], |row| {
            row.get(0)
        })?;
    if !exists {
        return Ok(());
    }
    let text = audit::encode(facts);
    db.prepare_cached(SAVE_AUDIT)?.execute(params![
        owner.user,
        owner.profile,
        id(repo.0),
        facts.checked_at.0,
        text
    ])?;
    Ok(())
}

pub(super) fn repo_failures(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<RepoFailure>> {
    rows(
        db,
        REPO_FAILURES,
        params![owner.user, owner.profile],
        |row| {
            Ok(RepoFailure {
                repo: RepoId(read_id(row, 0)?),
                resource: RepoResource::read(row, 1)?,
                failure: SyncFailure {
                    error: SyncError::read(row, 2)?,
                    at: Timestamp(row.get(3)?),
                },
            })
        },
    )
}

pub(super) fn save_repo_failures(
    db: &Connection,
    owner: &Owner,
    items: &[(RepoId, RepoResource)],
    failure: SyncFailure,
) -> rusqlite::Result<()> {
    for &(repo, resource) in items {
        if !exists(db, REPO_EXISTS, owner, repo.0)? {
            continue;
        }
        execute(
            db,
            SAVE_REPO_FAILURE,
            params![
                owner.user,
                owner.profile,
                id(repo.0),
                resource.code(),
                failure.error.code(),
                failure.at.0,
            ],
        )?;
    }
    Ok(())
}

pub(super) fn run_activity(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<RunActivity>> {
    rows(
        db,
        RUN_ACTIVITY,
        params![owner.user, owner.profile],
        |row| {
            Ok(RunActivity {
                repo: RepoId(read_id(row, 0)?),
                running: row.get(1)?,
                latest_start: time(row, 2)?,
            })
        },
    )
}

pub(super) fn alerts(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<Alert>> {
    rows(db, ALERTS, params![owner.user, owner.profile], |row| {
        let kind = match row.get_ref(1)?.as_str()? {
            DEPENDABOT => AlertKind::Dependabot {
                severity: Severity::read(row, 3)?,
                summary: row.get(5)?,
                package: row.get(8)?,
            },
            SECRET => AlertKind::SecretScanning {
                secret_type: row.get(5)?,
                path: row.get(9)?,
                line: row.get(10)?,
            },
            _ => return Err(corrupt(1)),
        };
        Ok(Alert {
            repo_id: RepoId(read_id(row, 0)?),
            number: row.get(2)?,
            kind,
            state: AlertState::read(row, 4)?,
            url: url(row, 6)?,
            created_at: Timestamp(row.get(7)?),
        })
    })
}

pub(super) fn pull_requests(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<PullRequest>> {
    rows(db, PULLS, params![owner.user, owner.profile], |row| {
        Ok(PullRequest {
            repo_id: RepoId(read_id(row, 0)?),
            id: PullRequestId(read_id(row, 1)?),
            number: row.get(2)?,
            title: row.get(3)?,
            author: row.get(4)?,
            draft: row.get(5)?,
            branch: row.get(6)?,
            sha: row.get(7)?,
            url: url(row, 8)?,
            created_at: time(row, 9)?,
        })
    })
}

fn read_run(row: &Row<'_>) -> rusqlite::Result<Run> {
    Ok(Run {
        id: RunId(read_id(row, 0)?),
        repo_id: RepoId(read_id(row, 1)?),
        workflow: row.get(2)?,
        branch: row.get(3)?,
        sha: row.get(4)?,
        event: row.get(5)?,
        actor: row.get(6)?,
        status: RunStatus::read(row, 7)?,
        started_at: time(row, 8)?,
        ended_at: time(row, 9)?,
        url: url(row, 10)?,
        title: row.get(11)?,
    })
}

pub(super) fn runs(db: &rusqlite::Transaction<'_>, owner: &Owner) -> rusqlite::Result<Vec<Run>> {
    rows(db, RUNS, params![owner.user, owner.profile], read_run)
}

pub(super) fn deciding_runs(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<Run>> {
    rows(
        db,
        DECIDING_RUNS,
        params![owner.user, owner.profile],
        read_run,
    )
}

pub(super) fn repo_runs(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
    repo: RepoId,
) -> rusqlite::Result<Vec<Run>> {
    rows(
        db,
        REPO_RUNS,
        params![owner.user, owner.profile, id(repo.0)],
        read_run,
    )
}

pub(super) fn update_record(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Option<UpdateRecord>> {
    let mut found = rows(
        db,
        UPDATE_RECORD,
        params![owner.user, owner.profile],
        |row| {
            let checked = match time(row, 1)? {
                Some(at) => {
                    let latest = match row.get::<_, Option<String>>(2)? {
                        Some(version) => Some(Release {
                            version,
                            published_at: time(row, 3)?,
                            notes: row.get(4)?,
                            notes_truncated: row.get(5)?,
                            url: url(row, 6)?,
                        }),
                        None => None,
                    };
                    Some(Checked { at, latest })
                }
                None => None,
            };
            Ok(UpdateRecord {
                attempted_at: Timestamp(row.get(0)?),
                checked,
            })
        },
    )?;
    Ok(found.pop())
}

pub(super) fn save_update_record(
    db: &Connection,
    owner: &Owner,
    record: &UpdateRecord,
) -> rusqlite::Result<()> {
    let checked = record.checked.as_ref();
    let latest = checked.and_then(|checked| checked.latest.as_ref());
    execute(
        db,
        SAVE_UPDATE_RECORD,
        params![
            owner.user,
            owner.profile,
            record.attempted_at.0,
            secs(checked.map(|checked| checked.at)),
            latest.map(|release| release.version.as_str()),
            secs(latest.and_then(|release| release.published_at)),
            latest.map(|release| release.notes.as_str()),
            latest.map(|release| release.notes_truncated),
            latest.map(|release| release.url.as_str()),
        ],
    )
}

pub(super) fn deployments(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<Deployment>> {
    rows(db, DEPLOYMENTS, params![owner.user, owner.profile], |row| {
        Ok(Deployment {
            repo_id: RepoId(read_id(row, 0)?),
            id: DeploymentId(read_id(row, 1)?),
            environment: row.get(2)?,
            version: row.get(3)?,
            state: DeploymentState::read(row, 4)?,
            created_at: Timestamp(row.get(5)?),
            actor: row.get(6)?,
            url: url(row, 7)?,
        })
    })
}

pub(super) fn jobs(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
    run: RunId,
) -> rusqlite::Result<CachedJobs> {
    let mut jobs = rows(
        db,
        JOBS,
        params![owner.user, owner.profile, id(run.0)],
        |row| {
            Ok(Job {
                id: JobId(read_id(row, 0)?),
                run_id: run,
                name: row.get(1)?,
                origin: RunnerOrigin::read(row, 2)?,
                runner: row.get(3)?,
                status: RunStatus::read(row, 4)?,
                started_at: time(row, 5)?,
                ended_at: time(row, 6)?,
                steps: Vec::new(),
            })
        },
    )?;
    for job in &mut jobs {
        job.steps = rows(
            db,
            STEPS,
            params![owner.user, owner.profile, id(job.id.0)],
            |row| {
                Ok(Step {
                    number: row.get(0)?,
                    name: row.get(1)?,
                    status: RunStatus::read(row, 2)?,
                    started_at: time(row, 3)?,
                    ended_at: time(row, 4)?,
                })
            },
        )?;
    }
    let updated_at = rows(
        db,
        JOBS_UPDATED,
        params![owner.user, owner.profile, id(run.0)],
        |row| time(row, 0),
    )?;
    Ok(CachedJobs {
        jobs,
        updated_at: updated_at.into_iter().flatten().next(),
    })
}

pub(super) fn save_jobs(
    db: &Connection,
    owner: &Owner,
    run: RunId,
    jobs: &[Job],
    at: Timestamp,
) -> rusqlite::Result<()> {
    if !exists(db, RUN_EXISTS, owner, run.0)? {
        return Ok(());
    }
    execute(db, DROP_JOBS, params![owner.user, owner.profile, id(run.0)])?;
    for job in jobs {
        execute(
            db,
            SAVE_JOB,
            params![
                owner.user,
                owner.profile,
                id(job.id.0),
                id(run.0),
                job.name,
                job.origin.code(),
                job.runner,
                job.status.code(),
                secs(job.started_at),
                secs(job.ended_at),
            ],
        )?;
        for step in &job.steps {
            execute(
                db,
                SAVE_STEP,
                params![
                    owner.user,
                    owner.profile,
                    id(job.id.0),
                    step.number,
                    step.name,
                    step.status.code(),
                    secs(step.started_at),
                    secs(step.ended_at),
                ],
            )?;
        }
    }
    execute(
        db,
        TOUCH_JOBS,
        params![owner.user, owner.profile, id(run.0), at.0],
    )
}

pub(super) fn save_sync_state(
    db: &Connection,
    owner: &Owner,
    state: SyncState,
) -> rusqlite::Result<()> {
    if !exists(db, ACCOUNT_EXISTS, owner, state.account_id.0)? {
        return Ok(());
    }
    execute(
        db,
        SAVE_SYNC_STATE,
        params![
            owner.user,
            owner.profile,
            id(state.account_id.0),
            state.resource.code(),
            secs(state.last_ok),
            state.last_error.map(|failure| failure.error.code()),
            state.last_error.map(|failure| failure.at.0),
        ],
    )
}

pub(super) fn sync_states(
    db: &rusqlite::Transaction<'_>,
    owner: &Owner,
) -> rusqlite::Result<Vec<SyncState>> {
    rows(db, SYNC_STATES, params![owner.user, owner.profile], |row| {
        let last_error = match time(row, 4)? {
            Some(at) => Some(SyncFailure {
                error: SyncError::read(row, 3)?,
                at,
            }),
            None => None,
        };
        Ok(SyncState {
            account_id: AccountId(read_id(row, 0)?),
            resource: Resource::read(row, 1)?,
            last_ok: time(row, 2)?,
            last_error,
        })
    })
}
