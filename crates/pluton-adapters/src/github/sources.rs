//! Los puertos de la aplicación sobre el transporte, y la traducción de cada respuesta al dominio.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use std::sync::Arc;

use pluton_application::ports::{
    AlertSource, AppInstallation, CiSource, DeploymentSource, FetchError, Identity,
    IdentityProvider, InstallationSource, PullRequestSource, RepoSource,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::{Alert, AlertKind, AlertState, Severity};
use pluton_domain::ci::{Conclusion, Job, Run, RunStatus, RunnerOrigin, Step};
use pluton_domain::deployment::{Deployment, DeploymentState};
use pluton_domain::detail::MAX_TITLE;
use pluton_domain::id::{AccountId, DeploymentId, JobId, PullRequestId, RepoId, RunId};
use pluton_domain::labels::LabelRules;
use pluton_domain::link::GitHubUrl;
use pluton_domain::log::LogTail;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::Resource;
use pluton_domain::text::{file_path, plain};
use pluton_domain::time::Timestamp;
use reqwest::Url;
use secrecy::SecretString;

use super::transport::{Page, Session, Target, invalid};
use super::{GitHubClient, dto, time};

/// Repositorios de muestra para saber qué puede leer un token.
const PROBE_REPOS: usize = 3;
/// Como mucho, estados consultados por entorno hasta dar con uno con resultado.
const STATUSES_PER_ENVIRONMENT: u8 = 3;
/// Y en total por repositorio.
const STATUSES_PER_REPO: usize = 20;
const HIDE_SECRET: (&str, &str) = ("hide_secret", "true");
const PAGE: (&str, &str) = ("per_page", "100");
const OPEN: (&str, &str) = ("state", "open");
const NO_PULLS: (&str, &str) = ("exclude_pull_requests", "true");
/// Cuánto vale la lista de la rama principal mientras las ejecuciones recientes no cambian. Cubre lo que no se nota
/// en ellas: repetir una ejecución antigua.
const BRANCH_MAX_AGE: Duration = Duration::from_mins(15);

/// Los nombres van a la ruta: solo los caracteres que GitHub admite.
pub(super) fn is_name(name: &str, max: usize) -> bool {
    !name.is_empty()
        && name.len() <= max
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

pub(super) fn is_owner(owner: &str) -> bool {
    is_name(owner, 39) && !owner.contains('.')
}

pub(super) fn timestamp(text: &str) -> Result<Timestamp, FetchError> {
    time::parse(text).ok_or_else(invalid)
}

pub(super) fn optional_timestamp(text: Option<&str>) -> Option<Timestamp> {
    text.and_then(time::parse)
}

pub(super) fn link(url: &str) -> Result<GitHubUrl, FetchError> {
    GitHubUrl::parse(url).map_err(|_| invalid())
}

pub(super) fn login(user: Option<&dto::Login>) -> String {
    user.map_or_default(|user| user.login.clone())
}

/// Ante una gravedad desconocida, mejor avisar de más.
pub(super) fn severity(text: Option<&str>) -> Severity {
    match text {
        Some("low") => Severity::Low,
        Some("medium" | "moderate") => Severity::Medium,
        Some("critical") => Severity::Critical,
        _ => Severity::High,
    }
}

pub(super) fn alert_state(text: Option<&str>) -> AlertState {
    match text {
        Some("dismissed" | "auto_dismissed") => AlertState::Dismissed,
        Some("fixed" | "resolved") => AlertState::Fixed,
        _ => AlertState::Open,
    }
}

/// Una conclusión desconocida es neutra: ni rompe la rama ni la da por buena.
pub(super) fn status(status: Option<&str>, conclusion: Option<&str>) -> RunStatus {
    let conclusion = conclusion.map(|text| match text {
        "success" => Conclusion::Success,
        "failure" => Conclusion::Failure,
        "cancelled" => Conclusion::Cancelled,
        "skipped" => Conclusion::Skipped,
        "timed_out" => Conclusion::TimedOut,
        "action_required" => Conclusion::ActionRequired,
        "startup_failure" => Conclusion::StartupFailure,
        "stale" => Conclusion::Stale,
        _ => Conclusion::Neutral,
    });
    match status {
        Some("completed") => RunStatus::Completed(conclusion.unwrap_or(Conclusion::Neutral)),
        Some("in_progress") => RunStatus::InProgress,
        Some("waiting") => RunStatus::Waiting,
        Some("queued" | "requested" | "pending") => RunStatus::Queued,
        _ => conclusion.map_or(RunStatus::Queued, RunStatus::Completed),
    }
}

fn deployment_state(text: &str) -> DeploymentState {
    match text {
        "queued" => DeploymentState::Queued,
        "in_progress" => DeploymentState::InProgress,
        "success" => DeploymentState::Success,
        "failure" => DeploymentState::Failure,
        "error" => DeploymentState::Error,
        "inactive" => DeploymentState::Inactive,
        _ => DeploymentState::Pending,
    }
}

/// La etiqueta `self-hosted` o un ejecutor fuera del grupo de GitHub indican uno propio. En cola no hay ejecutor y
/// solo quedan las etiquetas pedidas.
fn origin(job: &dto::Job) -> RunnerOrigin {
    let has_label = |wanted: &str| job.labels.iter().any(|label| label == wanted);
    let github_runner = job.runner_group_name.as_deref() == Some("GitHub Actions")
        || job
            .runner_name
            .as_deref()
            .is_some_and(|name| name.starts_with("GitHub Actions"));
    let hosted_label = job.labels.iter().any(|label| {
        ["ubuntu-", "windows-", "macos-"]
            .iter()
            .any(|prefix| label.starts_with(prefix))
    });
    let has_runner = job.runner_name.as_deref().is_some_and(|n| !n.is_empty());
    if !has_label("self-hosted") && (github_runner || (!has_runner && hosted_label)) {
        RunnerOrigin::GitHubHosted
    } else {
        RunnerOrigin::SelfHosted
    }
}

fn is_production(raw: &dto::Deployment) -> bool {
    raw.production_environment == Some(true) || raw.environment.eq_ignore_ascii_case("production")
}

/// Orden en que se resuelven los entornos: producción, los permanentes y los efímeros.
const PRODUCTION: u8 = 0;
const PERMANENT: u8 = 1;
const TRANSIENT: u8 = 2;

fn priority(raw: &dto::Deployment) -> u8 {
    if is_production(raw) {
        PRODUCTION
    } else if raw.transient_environment == Some(true) {
        TRANSIENT
    } else {
        PERMANENT
    }
}

/// Lo que se sabe de un entorno mientras se consultan estados.
struct Environment {
    priority: u8,
    /// Puede haber despliegues suyos en páginas que no se han pedido.
    truncated: bool,
    /// Despliegues sin consultar.
    unqueried: usize,
    queried: u8,
    resolved: bool,
}

impl Environment {
    /// Un fallo suyo podría haber quedado sin ver.
    fn may_hide_a_failure(&self) -> bool {
        self.priority != TRANSIENT && !self.resolved && (self.unqueried > 0 || self.truncated)
    }
}

/// Lo que hay que saber de cada entorno, y sus despliegues en el orden en que se consultan.
type Candidates<'a> = (
    HashMap<&'a str, Environment>,
    Vec<(Timestamp, &'a dto::Deployment)>,
);

fn by_priority<'a>(
    pages: impl Iterator<Item = &'a Page<Vec<dto::Deployment>>>,
) -> Result<Candidates<'a>, FetchError> {
    let mut environments: HashMap<&str, Environment> = HashMap::new();
    let mut candidates = Vec::new();
    for page in pages {
        for raw in page.data.iter() {
            let environment = environments
                .entry(raw.environment.as_str())
                .or_insert(Environment {
                    priority: TRANSIENT,
                    truncated: page.next.is_some(),
                    unqueried: 0,
                    queried: 0,
                    resolved: false,
                });
            environment.priority = environment.priority.min(priority(raw));
            environment.unqueried += 1;
            candidates.push((timestamp(&raw.created_at)?, raw));
        }
    }
    candidates.sort_by_cached_key(|&(at, raw)| {
        let priority = environments
            .get(raw.environment.as_str())
            .map_or(TRANSIENT, |environment| environment.priority);
        (priority, Reverse((at, raw.id)))
    });
    Ok((environments, candidates))
}

/// `None` si el nombre no se puede poner en una ruta.
fn repo(account: AccountId, raw: &dto::Repo) -> Option<Repo> {
    if !is_owner(&raw.owner.login) || !is_name(&raw.name, 100) {
        return None;
    }
    let visibility = match raw.visibility.as_deref() {
        Some("public") => Visibility::Public,
        Some("internal") => Visibility::Internal,
        Some("private") => Visibility::Private,
        _ if raw.private => Visibility::Private,
        _ => Visibility::Public,
    };
    Some(Repo {
        id: RepoId(raw.id),
        account_id: account,
        owner: raw.owner.login.clone(),
        name: raw.name.clone(),
        visibility,
        default_branch: raw.default_branch.clone().unwrap_or_default(),
        archived: raw.archived,
        fork: raw.fork,
        last_activity: optional_timestamp(raw.pushed_at.as_deref()),
    })
}

fn dependabot_alert(repo: RepoId, raw: &dto::DependabotAlert) -> Result<Alert, FetchError> {
    let advisory = raw.security_advisory.as_ref();
    let level = raw
        .security_vulnerability
        .as_ref()
        .and_then(|vulnerability| vulnerability.severity.as_deref())
        .or_else(|| advisory.and_then(|advisory| advisory.severity.as_deref()));
    Ok(Alert {
        repo_id: repo,
        number: raw.number,
        kind: AlertKind::Dependabot {
            severity: severity(level),
            summary: advisory
                .and_then(|advisory| advisory.summary.clone())
                .unwrap_or_default(),
            package: raw
                .dependency
                .as_ref()
                .and_then(|dependency| dependency.package.as_ref())
                .and_then(|package| package.name.as_deref())
                .map_or_else(String::new, |name| plain(name, MAX_TITLE).0),
        },
        state: alert_state(raw.state.as_deref()),
        url: link(&raw.html_url)?,
        created_at: timestamp(&raw.created_at)?,
    })
}

fn secret_alert(repo: RepoId, raw: &dto::SecretAlert) -> Result<Alert, FetchError> {
    let location = &raw.first_location_detected;
    let path = location.path.as_deref().and_then(file_path);
    // Una línea sin archivo no dice nada.
    let line = path
        .as_ref()
        .and(location.start_line)
        .filter(|&line| line > 0);
    Ok(Alert {
        repo_id: repo,
        number: raw.number,
        kind: AlertKind::SecretScanning {
            secret_type: raw
                .secret_type_display_name
                .clone()
                .or_else(|| raw.secret_type.clone())
                .unwrap_or_default(),
            path,
            line,
        },
        state: alert_state(raw.state.as_deref()),
        url: link(&raw.html_url)?,
        created_at: timestamp(&raw.created_at)?,
    })
}

fn pull_request(repo: RepoId, raw: &dto::PullRequest) -> Result<PullRequest, FetchError> {
    Ok(PullRequest {
        id: PullRequestId(raw.id),
        repo_id: repo,
        number: raw.number,
        title: raw.title.clone(),
        author: login(raw.user.as_ref()),
        draft: raw.draft,
        branch: raw.head.branch.clone(),
        sha: raw.head.sha.clone(),
        url: link(&raw.html_url)?,
        created_at: optional_timestamp(raw.created_at.as_deref()),
    })
}

/// Dependabot numera cada actualización (`cargo in /. - Update #123`): sin el número son el mismo flujo.
fn workflow(raw: &dto::Run) -> String {
    let name = raw.name.as_deref().or(raw.path.as_deref());
    let name = name.unwrap_or_default();
    match name.rsplit_once(" - Update #") {
        Some((flow, number))
            if raw.event == "dynamic" && number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            flow.to_owned()
        }
        _ => name.to_owned(),
    }
}

fn run(repo: RepoId, raw: &dto::Run) -> Result<Run, FetchError> {
    let status = status(raw.status.as_deref(), raw.conclusion.as_deref());
    let ended = matches!(status, RunStatus::Completed(_));
    Ok(Run {
        id: RunId(raw.id),
        repo_id: repo,
        workflow: workflow(raw),
        title: super::insight::first_line(raw.display_title.as_deref()).unwrap_or_default(),
        branch: raw.head_branch.clone().unwrap_or_default(),
        sha: raw.head_sha.clone(),
        event: raw.event.clone(),
        actor: login(raw.actor.as_ref()),
        status,
        started_at: optional_timestamp(raw.started_at.as_deref().or(raw.created_at.as_deref())),
        ended_at: optional_timestamp(raw.updated_at.as_deref()).filter(|_| ended),
        url: link(&raw.html_url)?,
    })
}

/// Alguna ejecución que no ha terminado.
fn has_unfinished(runs: &dto::Runs) -> bool {
    runs.workflow_runs
        .iter()
        .any(|run| run.status.as_deref() != Some("completed"))
}

fn job(raw: &dto::Job) -> Job {
    Job {
        id: JobId(raw.id),
        run_id: RunId(raw.run_id),
        name: raw.name.clone(),
        origin: origin(raw),
        runner: raw.runner_name.clone().filter(|name| !name.is_empty()),
        status: status(raw.status.as_deref(), raw.conclusion.as_deref()),
        started_at: optional_timestamp(raw.started_at.as_deref()),
        ended_at: optional_timestamp(raw.completed_at.as_deref()),
        steps: raw
            .steps
            .iter()
            .map(|step| Step {
                number: step.number,
                name: step.name.clone(),
                status: status(step.status.as_deref(), step.conclusion.as_deref()),
                started_at: optional_timestamp(step.started_at.as_deref()),
                ended_at: optional_timestamp(step.completed_at.as_deref()),
            })
            .collect(),
    }
}

/// Las versiones que son un commit se abrevian.
fn version(reference: &str) -> String {
    let is_sha = reference.len() == 40 && reference.bytes().all(|b| b.is_ascii_hexdigit());
    match reference.get(..7) {
        Some(short) if is_sha => short.to_owned(),
        _ => reference.to_owned(),
    }
}

impl GitHubClient {
    /// `/repos/{owner}/{name}/…`, solo con nombres válidos.
    pub(super) fn repo_url(
        &self,
        repo: &Repo,
        rest: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Url, FetchError> {
        if !is_owner(&repo.owner) || !is_name(&repo.name, 100) {
            return Err(invalid());
        }
        let mut segments = vec!["repos", repo.owner.as_str(), repo.name.as_str()];
        segments.extend_from_slice(rest);
        self.transport.url(&segments, query)
    }

    /// Los repositorios del propietario que ve el token.
    async fn list_repos(
        &self,
        session: &Session<'_>,
        owner: &str,
        owner_type: OwnerType,
    ) -> Result<Vec<Arc<Vec<dto::Repo>>>, FetchError> {
        if session.is_app_user() {
            return self.installation_repos(session, owner).await;
        }
        let url = match owner_type {
            OwnerType::User => self.transport.url(
                &["user", "repos"],
                &[PAGE, ("affiliation", "owner"), ("sort", "full_name")],
            )?,
            OwnerType::Organization => self.transport.url(
                &["orgs", owner, "repos"],
                &[PAGE, ("type", "all"), ("sort", "full_name")],
            )?,
        };
        session.fetch_all(url, &[], Target::Query).await
    }

    /// Las instalaciones de la GitHub App a las que llega la persona.
    async fn installations_of(
        &self,
        session: &Session<'_>,
    ) -> Result<Vec<Arc<dto::Installations>>, FetchError> {
        let url = self.transport.url(&["user", "installations"], &[PAGE])?;
        session.fetch_all(url, &[], Target::Query).await
    }

    /// Con la sesión de la aplicación, los repositorios son los de su instalación en ese propietario.
    async fn installation_repos(
        &self,
        session: &Session<'_>,
        owner: &str,
    ) -> Result<Vec<Arc<Vec<dto::Repo>>>, FetchError> {
        let pages = self.installations_of(session).await?;
        let installation = pages
            .iter()
            .flat_map(|page| &page.installations)
            .find(|installation| {
                installation.suspended_at.is_none()
                    && installation
                        .account
                        .as_ref()
                        .is_some_and(|account| account.login.eq_ignore_ascii_case(owner))
            })
            // Sin instalarla en ese propietario no hay permiso.
            .ok_or(FetchError::NoPermission)?;
        let id = installation.id.to_string();
        let url = self
            .transport
            .url(&["user", "installations", &id, "repositories"], &[PAGE])?;
        let pages = session
            .fetch_all::<dto::InstallationRepos>(url, &[], Target::Query)
            .await?;
        Ok(pages
            .iter()
            .map(|page| Arc::new(page.repositories.clone()))
            .collect())
    }

    /// Con un token de organización pendiente de aprobación solo se ve lo público. GitHub no lo dice, así que se
    /// deduce de no ver ningún repositorio privado. Una organización sin privados da el mismo resultado.
    async fn organization_access(
        &self,
        session: &Session<'_>,
        owner: &str,
    ) -> Result<AccessState, FetchError> {
        let url = self.transport.url(
            &["orgs", owner, "repos"],
            &[("type", "private"), ("per_page", "1")],
        )?;
        let private = session.fetch::<Vec<dto::Repo>>(url, Target::Query).await?;
        Ok(if private.data.is_empty() {
            AccessState::PendingApproval
        } else {
            AccessState::Granted
        })
    }

    fn probe_url(&self, repo: &Repo, resource: Resource) -> Result<Url, FetchError> {
        const ONE: (&str, &str) = ("per_page", "1");
        match resource {
            Resource::DependabotAlerts => self.repo_url(repo, &["dependabot", "alerts"], &[ONE]),
            Resource::SecretAlerts => {
                self.repo_url(repo, &["secret-scanning", "alerts"], &[ONE, HIDE_SECRET])
            }
            Resource::PullRequests => self.repo_url(repo, &["pulls"], &[ONE]),
            Resource::Runs => self.repo_url(repo, &["actions", "runs"], &[ONE]),
            Resource::Deployments => self.repo_url(repo, &["deployments"], &[ONE]),
            Resource::Repos => Err(invalid()),
        }
    }

    /// Si alguno de los repositorios de muestra responde con datos. El contenido no se interpreta.
    async fn can_read(
        &self,
        session: &Session<'_>,
        samples: &[Repo],
        resource: Resource,
    ) -> Result<bool, FetchError> {
        for sample in samples {
            let url = self.probe_url(sample, resource)?;
            let answer = if resource == Resource::Runs {
                session
                    .fetch::<dto::Runs>(url, Target::Query)
                    .await
                    .map(drop)
            } else {
                session
                    .fetch::<Vec<serde::de::IgnoredAny>>(url, Target::Query)
                    .await
                    .map(drop)
            };
            match answer {
                Ok(()) => return Ok(true),
                Err(FetchError::NoPermission) => return Ok(false),
                Err(FetchError::Unavailable) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(false)
    }
}

impl IdentityProvider for GitHubClient {
    async fn identify(&self, owner: &str, token: &SecretString) -> Result<Identity, FetchError> {
        if !is_owner(owner) {
            return Err(FetchError::Unavailable);
        }
        let session = self.transport.session(token)?;
        let url = self.transport.url(&["users", owner], &[])?;
        let page = session.fetch::<dto::User>(url, Target::Lookup).await?;
        let user = &page.data;
        let owner_type = if user.kind == "Organization" {
            OwnerType::Organization
        } else {
            OwnerType::User
        };
        let access = match owner_type {
            // Con la GitHub App manda la instalación: sin ella, listar sus repositorios se rechaza.
            _ if session.is_app_user() => AccessState::Granted,
            OwnerType::Organization => self.organization_access(&session, &user.login).await?,
            OwnerType::User => {
                // Un token personal solo sirve para su propio usuario.
                let url = self.transport.url(&["user"], &[])?;
                let own = session.fetch::<dto::Login>(url, Target::Query).await?;
                if !own.data.login.eq_ignore_ascii_case(&user.login) {
                    return Err(FetchError::NoPermission);
                }
                AccessState::Granted
            }
        };
        Ok(Identity {
            id: AccountId(user.id),
            owner: user.login.clone(),
            owner_type,
            expires_at: page.expires_at,
            access,
        })
    }

    /// Los repositorios siempre; el resto, si algún repositorio de muestra (privados primero) responde con datos. Una
    /// función desactivada en todas las muestras no cuenta como legible. Como mucho 3 peticiones por dato. Lo excluido
    /// no entra en la muestra.
    async fn readable(
        &self,
        identity: &Identity,
        token: &SecretString,
        rules: &LabelRules,
    ) -> Result<Vec<Resource>, FetchError> {
        let session = self.transport.session(token)?;
        let pages = self
            .list_repos(&session, &identity.owner, identity.owner_type)
            .await?;
        let mut samples: Vec<Repo> = pages
            .iter()
            .flat_map(|page| page.iter())
            .filter_map(|raw| repo(identity.id, raw))
            .filter(|repo| repo.owner.eq_ignore_ascii_case(&identity.owner))
            // Antes de recortar: la muestra se completa con los que sí se pueden consultar.
            .filter(|repo| !rules.is_excluded(&repo.owner, &repo.name))
            .collect();
        samples.sort_by_key(|repo| (repo.visibility == Visibility::Public, repo.archived));
        samples.truncate(PROBE_REPOS);

        let mut readable = vec![Resource::Repos];
        for resource in Resource::ALL.into_iter().filter(|&r| r != Resource::Repos) {
            if self.can_read(&session, &samples, resource).await? {
                readable.push(resource);
            }
        }
        Ok(readable)
    }

    async fn owners(&self, token: &SecretString) -> Result<Vec<String>, FetchError> {
        let session = self.transport.session(token)?;
        if !session.is_classic() {
            return Ok(Vec::new());
        }
        let url = self.transport.url(&["user"], &[])?;
        let own = session.fetch::<dto::Login>(url, Target::Query).await?;
        let mut owners = vec![own.data.login.clone()];
        let url = self
            .transport
            .url(&["user", "orgs"], &[("per_page", "100")])?;
        // Sin `read:org` no se pueden leer: queda el propio usuario.
        match session
            .fetch_all::<Vec<dto::Login>>(url, &[], Target::Query)
            .await
        {
            Ok(pages) => owners.extend(
                pages
                    .iter()
                    .flat_map(|page| page.iter())
                    .map(|org| org.login.clone())
                    .filter(|login| is_owner(login)),
            ),
            Err(FetchError::NoPermission) => {}
            Err(error) => return Err(error),
        }
        Ok(owners)
    }
}

impl InstallationSource for GitHubClient {
    async fn installations(
        &self,
        token: &SecretString,
    ) -> Result<Vec<AppInstallation>, FetchError> {
        let session = self.transport.session(token)?;
        let pages = self.installations_of(&session).await?;
        Ok(pages
            .iter()
            .flat_map(|page| &page.installations)
            .filter_map(|raw| {
                let account = raw.account.as_ref().filter(|each| is_owner(&each.login))?;
                Some(AppInstallation {
                    owner: account.login.clone(),
                    owner_type: if account.kind == "Organization" {
                        OwnerType::Organization
                    } else {
                        OwnerType::User
                    },
                    all_repositories: raw.repository_selection.as_deref() == Some("all"),
                    suspended: raw.suspended_at.is_some(),
                })
            })
            .collect())
    }
}

impl RepoSource for GitHubClient {
    async fn repos(
        &self,
        account: &Account,
        token: &SecretString,
    ) -> Result<Vec<Repo>, FetchError> {
        if !is_owner(&account.owner) {
            return Err(invalid());
        }
        let session = self.transport.session(token)?;
        let pages = self
            .list_repos(&session, &account.owner, account.owner_type)
            .await?;
        Ok(pages
            .iter()
            .flat_map(|page| page.iter())
            .filter_map(|raw| repo(account.id, raw))
            .filter(|repo| repo.owner.eq_ignore_ascii_case(&account.owner))
            .collect())
    }
}

impl AlertSource for GitHubClient {
    async fn dependabot_alerts(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<Alert>, FetchError> {
        let url = self.repo_url(repo, &["dependabot", "alerts"], &[OPEN, PAGE])?;
        let session = self.transport.session(token)?;
        let pages = session
            .fetch_all::<Vec<dto::DependabotAlert>>(url, &[], Target::RepoData)
            .await?;
        pages
            .iter()
            .flat_map(|page| page.iter())
            .map(|raw| dependabot_alert(repo.id, raw))
            .collect()
    }

    async fn secret_alerts(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<Alert>, FetchError> {
        let url = self.repo_url(
            repo,
            &["secret-scanning", "alerts"],
            &[OPEN, PAGE, HIDE_SECRET],
        )?;
        let session = self.transport.session(token)?;
        let pages = session
            .fetch_all::<Vec<dto::SecretAlert>>(url, &[HIDE_SECRET], Target::RepoData)
            .await?;
        pages
            .iter()
            .flat_map(|page| page.iter())
            .map(|raw| secret_alert(repo.id, raw))
            .collect()
    }
}

impl PullRequestSource for GitHubClient {
    async fn open_pull_requests(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<PullRequest>, FetchError> {
        let url = self.repo_url(repo, &["pulls"], &[OPEN, PAGE])?;
        let session = self.transport.session(token)?;
        let pages = session
            .fetch_all::<Vec<dto::PullRequest>>(url, &[], Target::RepoData)
            .await?;
        pages
            .iter()
            .flat_map(|page| page.iter())
            .map(|raw| pull_request(repo.id, raw))
            .collect()
    }
}

impl CiSource for GitHubClient {
    /// Las 100 más recientes. Si hay más, también las 100 más recientes de la rama principal, para que un flujo roto
    /// allí no quede tapado por la actividad de otras ramas. Esa segunda lista solo se vuelve a pedir si la primera
    /// ha cambiado, si tiene algo sin terminar o si ha pasado [`BRANCH_MAX_AGE`].
    async fn runs(&self, repo: &Repo, token: &SecretString) -> Result<Vec<Run>, FetchError> {
        let url = self.repo_url(repo, &["actions", "runs"], &[PAGE, NO_PULLS])?;
        let session = self.transport.session(token)?;
        let recent = session.fetch::<dto::Runs>(url, Target::RepoData).await?;
        let mut runs = recent
            .data
            .workflow_runs
            .iter()
            .map(|raw| run(repo.id, raw))
            .collect::<Result<Vec<Run>, FetchError>>()?;
        if recent.next.is_none() || repo.default_branch.is_empty() {
            return Ok(runs);
        }

        let url = self.repo_url(
            repo,
            &["actions", "runs"],
            &[PAGE, NO_PULLS, ("branch", &repo.default_branch)],
        )?;
        if !recent.unchanged {
            session.expire(&url);
        }
        let branch = session
            .fetch_single::<dto::Runs>(url, Target::Query, BRANCH_MAX_AGE, has_unfinished)
            .await?;
        let known: HashSet<RunId> = runs.iter().map(|run| run.id).collect();
        for raw in &branch.data.workflow_runs {
            if !known.contains(&RunId(raw.id)) {
                runs.push(run(repo.id, raw)?);
            }
        }
        Ok(runs)
    }

    async fn jobs(
        &self,
        repo: &Repo,
        run: RunId,
        token: &SecretString,
    ) -> Result<Vec<Job>, FetchError> {
        let run = run.0.to_string();
        let url = self.repo_url(
            repo,
            &["actions", "runs", &run, "jobs"],
            &[PAGE, ("filter", "latest")],
        )?;
        let session = self.transport.session(token)?;
        let pages = session
            .fetch_all::<dto::Jobs>(url, &[], Target::Query)
            .await?;
        let jobs: Vec<Job> = pages
            .iter()
            .flat_map(|page| page.jobs.iter())
            .map(job)
            .collect();
        if pages.iter().any(|page| jobs.len() < page.total_count) {
            return Err(invalid());
        }
        Ok(jobs)
    }

    /// Solo existe para pasos terminados; el que está en marcha responde «no disponible».
    async fn step_log(
        &self,
        repo: &Repo,
        job: JobId,
        step: u32,
        token: &SecretString,
    ) -> Result<LogTail, FetchError> {
        let (job, step) = (job.0.to_string(), step.to_string());
        let url = self.repo_url(
            repo,
            &["actions", "jobs", &job, "steps", &step, "logs"],
            &[],
        )?;
        self.transport.session(token)?.fetch_log(url).await
    }

    async fn job_log(
        &self,
        repo: &Repo,
        job: JobId,
        token: &SecretString,
    ) -> Result<LogTail, FetchError> {
        let job = job.0.to_string();
        let url = self.repo_url(repo, &["actions", "jobs", &job, "logs"], &[])?;
        self.transport.session(token)?.fetch_log(url).await
    }
}

impl DeploymentSource for GitHubClient {
    /// El estado va en otra petición por despliegue: por cada entorno solo se piden los más recientes, hasta dar con
    /// uno terminado (correcto, fallido o retirado); los que no se consultan no se entregan.
    ///
    /// Se miran los 100 más recientes y, si hay más y entre ellos no está producción, los de `production`. Si al llegar
    /// al tope queda sin resultado un entorno de producción o permanente, es un fallo: un despliegue roto no puede
    /// perderse en silencio. Los efímeros sin resultado se omiten.
    async fn deployments(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<Deployment>, FetchError> {
        let url = self.repo_url(repo, &["deployments"], &[PAGE])?;
        let session = self.transport.session(token)?;
        let recent = session
            .fetch::<Vec<dto::Deployment>>(url, Target::RepoData)
            .await?;
        let production = if recent.next.is_some() && !recent.data.iter().any(is_production) {
            let url = self.repo_url(
                repo,
                &["deployments"],
                &[("environment", "production"), PAGE],
            )?;
            Some(
                session
                    .fetch::<Vec<dto::Deployment>>(url, Target::Query)
                    .await?,
            )
        } else {
            None
        };

        let pages = std::iter::once(&recent).chain(&production);
        let (mut environments, candidates) = by_priority(pages)?;

        let url = link(&format!(
            "https://github.com/{}/{}/deployments",
            repo.owner, repo.name
        ))?;
        let mut deployments = Vec::new();
        let mut requests = 0;
        for (created_at, raw) in candidates {
            if requests >= STATUSES_PER_REPO {
                break;
            }
            let Some(environment) = environments.get_mut(raw.environment.as_str()) else {
                continue;
            };
            if environment.resolved || environment.queried >= STATUSES_PER_ENVIRONMENT {
                continue;
            }
            environment.queried += 1;
            environment.unqueried -= 1;
            requests += 1;
            let id = raw.id.to_string();
            let statuses = self.repo_url(
                repo,
                &["deployments", &id, "statuses"],
                &[("per_page", "1")],
            )?;
            let statuses = match session
                .fetch::<Vec<dto::DeploymentStatus>>(statuses, Target::Lookup)
                .await
            {
                Ok(statuses) => statuses,
                // El despliegue ya no está: se omite solo ese, no los del repositorio.
                Err(FetchError::Unavailable) => continue,
                Err(error) => return Err(error),
            };
            let state = statuses
                .data
                .first()
                .map_or(DeploymentState::Pending, |status| {
                    deployment_state(&status.state)
                });
            environment.resolved = state.is_final();
            deployments.push(Deployment {
                id: DeploymentId(raw.id),
                repo_id: repo.id,
                environment: raw.environment.clone(),
                version: version(&raw.reference),
                state,
                created_at,
                actor: login(raw.creator.as_ref()),
                url: url.clone(),
            });
        }
        if environments.values().any(Environment::may_hide_a_failure) {
            return Err(invalid());
        }
        Ok(deployments)
    }
}
