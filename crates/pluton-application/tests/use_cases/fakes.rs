//! Adaptadores falsos en memoria. Los futuros siempre están listos.

#![expect(
    clippy::unused_async_trait_impl,
    reason = "los puertos son asíncronos y los falsos responden al instante"
)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::Duration;

use pluton_application::ports::{
    Advisories, AdvisorySource, AlertSource, AuditReading, AuditSource, AuditStore, CachedJobs,
    CiSource, Clock, ConfigError, ConfigRepository, DataError, DataRepository, DeploymentSource,
    DetailSource, ExpirationStore, FetchError, Identity, IdentityProvider, InsightSource,
    NoticeStore, PackageSource, Planning, PlanningStore, PullRequestSource, ReleaseSource,
    RemoteJournal, RemoteWriter, RepoDataState, RepoDataStatus, RepoFailure, RepoResource,
    RepoSource, RepoUpdate, RunActivity, SecretError, SecretStore, TriageStore, UpdateStore,
    WriteError,
};
use pluton_application::{
    AppError, ConnectAccount, ConnectedAccount, Context, DisconnectAccount, GetRunDetail,
    GetTodayInbox, ListDeployments, ListRepoHealth, LogTail, ReadStepLog, RepoDeployments,
    RepoOverview, SecretString, StepRef, SyncData, SyncReport, SyncScope, TodayInbox, WatchCi,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::{Alert, AlertKind, AlertState, Severity};
use pluton_domain::audit::{AuditFacts, Contents, Protection};
use pluton_domain::ci::{Conclusion, Job, Run, RunStatus, RunnerOrigin};
use pluton_domain::commit::CommitDetail;
use pluton_domain::deployment::Deployment;
use pluton_domain::detail::{
    DependencyAlertDetail, MergeState, Mergeable, NoCode, PullRequestDetail, PullState,
    SecretAlertDetail, SecretCode,
};
use pluton_domain::expiry::Expiration;
use pluton_domain::git::review::Package as DependencyPackage;
use pluton_domain::graph::{BranchList, Commit};
use pluton_domain::id::{AccountId, JobId, RepoId, RunId};
use pluton_domain::insight::{Annotation, HistoryRun, RunInfo, WorkflowSource};
use pluton_domain::labels::LabelRules;
use pluton_domain::link::GitHubUrl;
use pluton_domain::notice::NoticeMemory;
use pluton_domain::preferences::Preferences;
use pluton_domain::profile::RepoProfile;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::Package;
use pluton_domain::release::{Release, UpdateRecord};
use pluton_domain::remote::{
    ActionEntry, ActionOutcome, MergeMethod, PullNow, RemoteAction, RemotePowers, TokenWrites,
};
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::{Resource, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use pluton_domain::triage::Triage;
use secrecy::ExposeSecret;

/// Valor centinela: no debe aparecer fuera del llavero.
pub const SENTINEL: &str = "fake-token-SENTINEL";
pub const MAX_AGE: Duration = Duration::from_hours(1);

pub fn block_on<F: Future + Send>(future: F) -> F::Output {
    let mut cx = TaskContext::from_waker(Waker::noop());
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn token() -> SecretString {
    SecretString::from(SENTINEL)
}

pub fn repo(id: u64, account: u64, owner: &str, name: &str) -> Repo {
    Repo {
        id: RepoId(id),
        account_id: AccountId(account),
        owner: owner.to_owned(),
        name: name.to_owned(),
        visibility: Visibility::Private,
        default_branch: "main".to_owned(),
        archived: false,
        fork: false,
        last_activity: None,
    }
}

pub fn alert(repo: u64, number: u32, kind: AlertKind) -> Alert {
    Alert {
        repo_id: RepoId(repo),
        number,
        kind,
        state: AlertState::Open,
        url: GitHubUrl::token_settings(),
        created_at: Timestamp(1),
    }
}

pub fn critical(repo: u64, number: u32) -> Alert {
    alert(
        repo,
        number,
        AlertKind::Dependabot {
            severity: Severity::Critical,
            summary: "example".to_owned(),
            package: "example".to_owned(),
        },
    )
}

pub fn leaked(repo: u64, number: u32) -> Alert {
    alert(
        repo,
        number,
        AlertKind::SecretScanning {
            secret_type: "example".to_owned(),
            path: None,
            line: None,
        },
    )
}

pub fn run(id: u64, repo: u64, status: RunStatus) -> Run {
    let start = i64::try_from(id).unwrap_or(0) * 1000;
    Run {
        id: RunId(id),
        repo_id: RepoId(repo),
        workflow: "build".to_owned(),
        title: String::new(),
        branch: "main".to_owned(),
        sha: "abc".to_owned(),
        event: "push".to_owned(),
        actor: "someone".to_owned(),
        status,
        started_at: Some(Timestamp(start)),
        ended_at: matches!(status, RunStatus::Completed(_)).then_some(Timestamp(start + 100)),
        url: GitHubUrl::token_settings(),
    }
}

pub fn success(id: u64, repo: u64) -> Run {
    run(id, repo, RunStatus::Completed(Conclusion::Success))
}

pub fn job(id: u64, run: u64) -> Job {
    Job {
        id: JobId(id),
        run_id: RunId(run),
        name: "test".to_owned(),
        origin: RunnerOrigin::SelfHosted,
        runner: None,
        status: RunStatus::InProgress,
        started_at: None,
        ended_at: None,
        steps: Vec::new(),
    }
}

/// Lo que «hay en GitHub».
#[derive(Default)]
pub struct Remote {
    pub audited: Vec<String>,
    pub audit_error: Option<FetchError>,
    pub identities: HashMap<String, Identity>,
    pub identity_error: Option<FetchError>,
    pub readable_error: Option<FetchError>,
    pub repos: Vec<Repo>,
    pub repos_error: Option<FetchError>,
    pub alerts: Vec<Alert>,
    pub pull_requests: Vec<PullRequest>,
    pub runs: Vec<Run>,
    pub deployments: Vec<Deployment>,
    pub jobs: Vec<Job>,
    pub errors: HashMap<(RepoId, RepoResource), FetchError>,
    /// Lo que tarda GitHub en contestar cada dato.
    pub latency: std::time::Duration,
    /// La lista de repositorios no responde nunca.
    pub hang: bool,
    pub jobs_error: Option<FetchError>,
    /// Los trabajos no responden nunca.
    pub hang_jobs: bool,
    pub step_log: Option<Result<String, FetchError>>,
    pub job_log: Option<Result<String, FetchError>>,
    /// Datos cuya **siguiente** petición no responde.
    pub stall: HashSet<(RepoId, RepoResource)>,
    /// Peticiones hechas, sin el token.
    pub calls: Vec<String>,
    /// La última versión publicada, o el fallo al preguntarla.
    pub release: Option<Result<Option<Release>, FetchError>>,
    /// El paquete publicado, su `SHA256SUMS` y su contenido.
    pub package: Option<Package>,
    pub sums: String,
    pub asset: Vec<u8>,
    /// Bajar el paquete falla así, tras entregar la mitad.
    pub download_error: Option<FetchError>,
    /// Con esto, pedir un detalle falla así.
    pub detail_error: Option<FetchError>,
    pub info: Option<RunInfo>,
    pub info_error: Option<FetchError>,
    pub annotations: Vec<Annotation>,
    pub annotations_error: Option<FetchError>,
    pub workflows: HashMap<String, WorkflowSource>,
    pub history: Vec<HistoryRun>,
    pub branches: BranchList,
    /// Por punto de partida (sha o rama).
    pub commits: HashMap<String, Vec<Commit>>,
    pub tags: Vec<(String, String)>,
    pub tags_error: Option<FetchError>,
    /// Sin dato, «ya no existe».
    pub commit_detail: Option<CommitDetail>,
    pub profile: Option<RepoProfile>,
    /// El PR al ir a tocarlo; sin él, uno listo para fusionar.
    pub pull_now: Option<PullNow>,
    /// El último commit de cualquier rama; sin él, [`HEAD`].
    pub branch_now: Option<String>,
    pub powers: Option<RemotePowers>,
    /// Lo que se ha enviado a GitHub.
    pub acted: Vec<RemoteAction>,
    pub act_error: Option<WriteError>,
    /// A quién llega el token.
    pub owners: Vec<String>,
}

/// El último commit del PR de las pruebas.
pub const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

pub fn ready_pull() -> PullNow {
    PullNow {
        base: "main".to_owned(),
        head: HEAD.to_owned(),
        state: PullState::Open,
        draft: false,
        mergeable: Mergeable::Yes,
        merge_state: MergeState::Clean,
    }
}

#[derive(Default)]
pub struct FakeGitHub(pub Mutex<Remote>);

impl FakeGitHub {
    /// Se queda sin responder, una sola vez, si la prueba lo pidió.
    async fn stall(&self, repo: &Repo, resource: RepoResource) {
        let (stalled, latency) = {
            let mut remote = lock(&self.0);
            (remote.stall.remove(&(repo.id, resource)), remote.latency)
        };
        if !latency.is_zero() {
            tokio::time::sleep(latency).await;
        }
        if stalled {
            std::future::pending::<()>().await;
        }
    }

    fn fetch<T: Clone>(
        &self,
        repo: &Repo,
        resource: RepoResource,
        token: &SecretString,
        data: impl Fn(&Remote) -> Vec<T>,
    ) -> Result<Vec<T>, FetchError> {
        assert_eq!(token.expose_secret(), SENTINEL);
        let mut remote = lock(&self.0);
        remote.calls.push(format!("{resource:?}:{}", repo.name));
        match remote.errors.get(&(repo.id, resource)) {
            Some(&error) => Err(error),
            None => Ok(data(&remote)),
        }
    }

    fn alerts(remote: &Remote, repo: RepoId, secret: bool) -> Vec<Alert> {
        remote
            .alerts
            .iter()
            .filter(|alert| {
                alert.repo_id == repo
                    && matches!(alert.kind, AlertKind::SecretScanning { .. }) == secret
            })
            .cloned()
            .collect()
    }
}

impl IdentityProvider for FakeGitHub {
    async fn identify(&self, owner: &str, _token: &SecretString) -> Result<Identity, FetchError> {
        let mut remote = lock(&self.0);
        remote.calls.push(format!("identify:{owner}"));
        if let Some(error) = remote.identity_error {
            return Err(error);
        }
        remote
            .identities
            .get(&owner.to_lowercase())
            .cloned()
            .ok_or(FetchError::Failed(
                pluton_domain::sync::SyncError::Unauthorized,
            ))
    }

    async fn readable(
        &self,
        identity: &Identity,
        _token: &SecretString,
        _rules: &LabelRules,
    ) -> Result<Vec<Resource>, FetchError> {
        let mut remote = lock(&self.0);
        remote.calls.push(format!("readable:{}", identity.owner));
        match remote.readable_error {
            Some(error) => Err(error),
            None => Ok(vec![Resource::Repos, Resource::Runs]),
        }
    }

    async fn owners(&self, token: &SecretString) -> Result<Vec<String>, FetchError> {
        Ok(self.asked("owners".to_owned(), token).owners.clone())
    }
}

impl RemoteWriter for FakeGitHub {
    async fn powers(&self, repo: &Repo, token: &SecretString) -> Result<RemotePowers, FetchError> {
        let remote = self.asked(format!("powers:{}", repo.name), token);
        Ok(remote.powers.clone().unwrap_or(RemotePowers {
            label_locked: false,
            token: TokenWrites::Yes,
            push: true,
            methods: vec![MergeMethod::Squash, MergeMethod::Merge],
        }))
    }

    async fn pull_now(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<PullNow, FetchError> {
        let remote = self.asked(format!("pull_now:{}#{number}", repo.name), token);
        Ok(remote.pull_now.clone().unwrap_or_else(ready_pull))
    }

    async fn branch_now(
        &self,
        repo: &Repo,
        branch: &str,
        token: &SecretString,
    ) -> Result<String, FetchError> {
        let remote = self.asked(format!("branch_now:{}/{branch}", repo.name), token);
        Ok(remote.branch_now.clone().unwrap_or_else(|| HEAD.to_owned()))
    }

    async fn act(
        &self,
        repo: &Repo,
        action: &RemoteAction,
        token: &SecretString,
    ) -> Result<Option<u32>, WriteError> {
        let mut remote = self.asked(format!("act:{}", repo.name), token);
        remote.acted.push(action.clone());
        match remote.act_error {
            Some(error) => Err(error),
            None => Ok(matches!(action, RemoteAction::Create { .. }).then_some(12)),
        }
    }
}

impl RepoSource for FakeGitHub {
    async fn repos(
        &self,
        account: &Account,
        _token: &SecretString,
    ) -> Result<Vec<Repo>, FetchError> {
        let hang = lock(&self.0).hang;
        if hang {
            std::future::pending::<()>().await;
        }
        let mut remote = lock(&self.0);
        remote.calls.push(format!("repos:{}", account.owner));
        if let Some(error) = remote.repos_error {
            return Err(error);
        }
        Ok(remote
            .repos
            .iter()
            .filter(|repo| repo.account_id == account.id)
            .cloned()
            .collect())
    }
}

impl AlertSource for FakeGitHub {
    async fn dependabot_alerts(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<Alert>, FetchError> {
        self.stall(repo, RepoResource::DependabotAlerts).await;
        self.fetch(repo, RepoResource::DependabotAlerts, token, |remote| {
            Self::alerts(remote, repo.id, false)
        })
    }

    async fn secret_alerts(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<Alert>, FetchError> {
        self.stall(repo, RepoResource::SecretAlerts).await;
        self.fetch(repo, RepoResource::SecretAlerts, token, |remote| {
            Self::alerts(remote, repo.id, true)
        })
    }
}

impl PullRequestSource for FakeGitHub {
    async fn open_pull_requests(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<PullRequest>, FetchError> {
        self.stall(repo, RepoResource::PullRequests).await;
        self.fetch(repo, RepoResource::PullRequests, token, |remote| {
            let mine = remote.pull_requests.iter().filter(|p| p.repo_id == repo.id);
            mine.cloned().collect()
        })
    }
}

fn tail_of(text: String) -> LogTail {
    LogTail {
        text,
        truncated: false,
    }
}

impl CiSource for FakeGitHub {
    async fn runs(&self, repo: &Repo, token: &SecretString) -> Result<Vec<Run>, FetchError> {
        self.stall(repo, RepoResource::Runs).await;
        self.fetch(repo, RepoResource::Runs, token, |remote| {
            let mine = remote.runs.iter().filter(|run| run.repo_id == repo.id);
            mine.cloned().collect()
        })
    }

    async fn jobs(
        &self,
        repo: &Repo,
        run: RunId,
        _token: &SecretString,
    ) -> Result<Vec<Job>, FetchError> {
        let hang = {
            let mut remote = lock(&self.0);
            remote.calls.push(format!("jobs:{}", repo.name));
            remote.hang_jobs
        };
        if hang {
            std::future::pending::<()>().await;
        }
        let remote = lock(&self.0);
        if let Some(error) = remote.jobs_error {
            return Err(error);
        }
        Ok(remote
            .jobs
            .iter()
            .filter(|job| job.run_id == run)
            .cloned()
            .collect())
    }

    async fn step_log(
        &self,
        repo: &Repo,
        _job: JobId,
        _step: u32,
        _token: &SecretString,
    ) -> Result<LogTail, FetchError> {
        let mut remote = lock(&self.0);
        remote.calls.push(format!("log:{}", repo.name));
        remote
            .step_log
            .clone()
            .unwrap_or(Err(FetchError::Unavailable))
            .map(tail_of)
    }

    async fn job_log(
        &self,
        repo: &Repo,
        _job: JobId,
        _token: &SecretString,
    ) -> Result<LogTail, FetchError> {
        let mut remote = lock(&self.0);
        remote.calls.push(format!("job_log:{}", repo.name));
        remote
            .job_log
            .clone()
            .unwrap_or(Err(FetchError::Unavailable))
            .map(tail_of)
    }
}

impl DeploymentSource for FakeGitHub {
    async fn deployments(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<Deployment>, FetchError> {
        self.stall(repo, RepoResource::Deployments).await;
        self.fetch(repo, RepoResource::Deployments, token, |remote| {
            let mine = remote.deployments.iter().filter(|d| d.repo_id == repo.id);
            mine.cloned().collect()
        })
    }
}

impl FakeGitHub {
    /// Apunta la petición y deja ver lo que hay.
    fn asked(&self, call: String, token: &SecretString) -> MutexGuard<'_, Remote> {
        assert_eq!(token.expose_secret(), SENTINEL);
        let mut remote = lock(&self.0);
        remote.calls.push(call);
        remote
    }

    fn detail<T>(&self, call: String, token: &SecretString, data: T) -> Result<T, FetchError> {
        assert_eq!(token.expose_secret(), SENTINEL);
        let mut remote = lock(&self.0);
        remote.calls.push(call);
        remote.detail_error.map_or(Ok(data), Err)
    }
}

impl InsightSource for FakeGitHub {
    async fn run_info(
        &self,
        repo: &Repo,
        run: RunId,
        token: &SecretString,
    ) -> Result<RunInfo, FetchError> {
        let remote = self.asked(format!("run_info:{}#{}", repo.name, run.0), token);
        remote
            .info_error
            .map_or_else(|| remote.info.clone().ok_or(FetchError::Unavailable), Err)
    }

    async fn annotations(
        &self,
        repo: &Repo,
        job: JobId,
        token: &SecretString,
    ) -> Result<Vec<Annotation>, FetchError> {
        let remote = self.asked(format!("annotations:{}#{}", repo.name, job.0), token);
        remote.annotations_error.map_or_else(
            || {
                let mine = remote.annotations.iter().filter(|a| a.job == job);
                Ok(mine.cloned().collect())
            },
            Err,
        )
    }

    async fn workflow(
        &self,
        _repo: &Repo,
        path: &str,
        commit: &str,
        token: &SecretString,
    ) -> Result<WorkflowSource, FetchError> {
        let remote = self.asked(format!("workflow:{path}@{commit}"), token);
        remote
            .workflows
            .get(path)
            .cloned()
            .ok_or(FetchError::Unavailable)
    }

    async fn flow_runs(
        &self,
        repo: &Repo,
        workflow: u64,
        branch: &str,
        token: &SecretString,
    ) -> Result<Vec<HistoryRun>, FetchError> {
        let call = format!("flow_runs:{}#{workflow}@{branch}", repo.name);
        Ok(self.asked(call, token).history.clone())
    }

    async fn tags(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<(String, String)>, FetchError> {
        let remote = self.asked(format!("tags:{}", repo.name), token);
        remote
            .tags_error
            .map_or_else(|| Ok(remote.tags.clone()), Err)
    }

    async fn commit_detail(
        &self,
        repo: &Repo,
        sha: &str,
        token: &SecretString,
    ) -> Result<CommitDetail, FetchError> {
        let remote = self.asked(format!("commit:{}@{sha}", repo.name), token);
        remote.commit_detail.clone().ok_or(FetchError::Unavailable)
    }

    async fn repo_profile(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<RepoProfile, FetchError> {
        let remote = self.asked(format!("profile:{}", repo.name), token);
        remote.profile.clone().ok_or(FetchError::Unavailable)
    }

    async fn branches(&self, repo: &Repo, token: &SecretString) -> Result<BranchList, FetchError> {
        let remote = self.asked(format!("branches:{}", repo.name), token);
        remote
            .detail_error
            .map_or_else(|| Ok(remote.branches.clone()), Err)
    }

    async fn commits(
        &self,
        _repo: &Repo,
        from: &str,
        token: &SecretString,
    ) -> Result<Vec<Commit>, FetchError> {
        let remote = self.asked(format!("commits:{from}"), token);
        remote
            .commits
            .get(from)
            .cloned()
            .ok_or(FetchError::Unavailable)
    }
}

impl DetailSource for FakeGitHub {
    async fn dependency_alert(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<DependencyAlertDetail, FetchError> {
        let call = format!("dependency_alert:{}#{number}", repo.name);
        self.detail(call, token, dependency_detail(number))
    }

    async fn secret_alert(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<SecretAlertDetail, FetchError> {
        let call = format!("secret_alert:{}#{number}", repo.name);
        self.detail(call, token, secret_detail(number))
    }

    async fn secret_code(
        &self,
        repo: &Repo,
        number: u32,
        location: u32,
        expand: u32,
        token: &SecretString,
    ) -> Result<SecretCode, FetchError> {
        let call = format!("secret_code:{}#{number}@{location}+{expand}", repo.name);
        self.detail(call, token, SecretCode::Withheld(NoCode::NotACommit))
    }

    async fn pull_request(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<PullRequestDetail, FetchError> {
        let call = format!("pull_request:{}#{number}", repo.name);
        self.detail(call, token, pull_detail(number))
    }
}

impl PackageSource for FakeGitHub {
    async fn package(&self, _version: &str, name: &str) -> Result<Option<Package>, FetchError> {
        let mut remote = lock(&self.0);
        remote.calls.push(format!("package {name}"));
        Ok(remote.package.clone())
    }

    async fn sums(&self, _version: &str) -> Result<String, FetchError> {
        Ok(lock(&self.0).sums.clone())
    }

    async fn download(
        &self,
        _version: &str,
        name: &str,
        _max: u64,
        mut sink: impl FnMut(&[u8]) -> bool + Send,
    ) -> Result<(), FetchError> {
        let (bytes, error) = {
            let mut remote = lock(&self.0);
            remote.calls.push(format!("download {name}"));
            (remote.asset.clone(), remote.download_error)
        };
        let half = bytes.len() / 2;
        sink(bytes.get(..half).unwrap_or_default());
        if let Some(error) = error {
            return Err(error);
        }
        sink(bytes.get(half..).unwrap_or_default());
        Ok(())
    }
}

impl AdvisorySource for FakeGitHub {
    async fn advisories(&self, packages: &[DependencyPackage]) -> Result<Advisories, FetchError> {
        lock(&self.0).calls.push("advisories".to_owned());
        Ok(Advisories {
            list: Vec::new(),
            asked: u32::try_from(packages.len()).unwrap_or(u32::MAX),
            complete: true,
        })
    }
}

impl ReleaseSource for FakeGitHub {
    async fn latest_release(&self) -> Result<Option<Release>, FetchError> {
        let mut remote = lock(&self.0);
        remote.calls.push("latest_release".to_owned());
        remote.release.clone().unwrap_or(Ok(None))
    }
}

pub fn dependency_detail(number: u32) -> DependencyAlertDetail {
    DependencyAlertDetail {
        number,
        state: AlertState::Open,
        severity: Severity::Critical,
        package: "example".to_owned(),
        ecosystem: "cargo".to_owned(),
        manifest_path: "Cargo.lock".to_owned(),
        scope: None,
        relationship: None,
        vulnerable_range: None,
        patched_version: None,
        cve_id: None,
        ghsa_id: None,
        cvss_tenths: None,
        cvss_vector: None,
        summary: "example".to_owned(),
        description: String::new(),
        description_truncated: false,
        published_at: None,
        updated_at: None,
        created_at: Timestamp(1),
        fixed_at: None,
        dismissed_at: None,
        dismissed_reason: None,
        url: GitHubUrl::token_settings(),
    }
}

pub fn secret_detail(number: u32) -> SecretAlertDetail {
    SecretAlertDetail {
        number,
        secret_type: "example".to_owned(),
        state: AlertState::Open,
        resolution: None,
        validity: None,
        publicly_leaked: None,
        provider: None,
        push_protection_bypassed: None,
        push_protection_bypassed_at: None,
        multi_repo: None,
        created_at: Timestamp(1),
        updated_at: None,
        resolved_at: None,
        locations: Vec::new(),
        more_locations: false,
        url: GitHubUrl::token_settings(),
    }
}

pub fn pull_detail(number: u32) -> PullRequestDetail {
    PullRequestDetail {
        number,
        title: "example".to_owned(),
        author: "someone".to_owned(),
        state: PullState::Open,
        draft: false,
        base_branch: "main".to_owned(),
        head_branch: "feature".to_owned(),
        head_sha: "abc".to_owned(),
        description: String::new(),
        description_truncated: false,
        additions: 1,
        deletions: 0,
        changed_files: 1,
        files: Vec::new(),
        more_files: false,
        mergeable: Mergeable::Yes,
        merge_state: MergeState::Clean,
        created_at: None,
        updated_at: None,
        url: GitHubUrl::token_settings(),
    }
}

#[derive(Default)]
pub struct Keyring {
    pub tokens: BTreeMap<String, SecretString>,
    pub failure: Option<SecretError>,
    /// Todas las operaciones intentadas.
    pub uses: u32,
}

#[derive(Default)]
pub struct FakeSecrets(pub Mutex<Keyring>);

impl FakeSecrets {
    fn open(&self) -> Result<MutexGuard<'_, Keyring>, SecretError> {
        let mut keyring = lock(&self.0);
        keyring.uses += 1;
        match keyring.failure {
            Some(error) => Err(error),
            None => Ok(keyring),
        }
    }
}

impl SecretStore for FakeSecrets {
    async fn token(
        &self,
        _ctx: &Context,
        owner: &str,
    ) -> Result<Option<SecretString>, SecretError> {
        Ok(self
            .open()?
            .tokens
            .get(&owner.to_ascii_lowercase())
            .cloned())
    }

    async fn set_token(
        &self,
        _ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> Result<(), SecretError> {
        // Como el llavero real, sin distinguir mayúsculas.
        let owner = owner.to_ascii_lowercase();
        self.open()?.tokens.insert(owner, token.clone());
        Ok(())
    }

    async fn delete_token(&self, _ctx: &Context, owner: &str) -> Result<(), SecretError> {
        self.open()?.tokens.remove(&owner.to_ascii_lowercase());
        Ok(())
    }
}

/// Todo lo que se guarda. `Debug` permite revisar que no haya tokens ni registros.
#[derive(Debug, Default)]
pub struct Db {
    pub accounts: Vec<Account>,
    pub repos: Vec<Repo>,
    pub alerts: Vec<Alert>,
    pub pull_requests: Vec<PullRequest>,
    pub runs: Vec<Run>,
    pub deployments: Vec<Deployment>,
    pub jobs: Vec<Job>,
    pub states: HashMap<(RepoId, RepoResource), (RepoDataState, Option<Timestamp>)>,
    pub jobs_updated_at: HashMap<RunId, Timestamp>,
    pub sync: Vec<SyncState>,
    pub failures: HashMap<(RepoId, RepoResource), SyncFailure>,
    pub fail_save_account: bool,
    pub update: Option<UpdateRecord>,
    pub audits: BTreeMap<RepoId, AuditFacts>,
}

impl Db {
    fn forget(&mut self, gone: &HashSet<RepoId>) {
        self.repos.retain(|repo| !gone.contains(&repo.id));
        self.audits.retain(|repo, _| !gone.contains(repo));
        self.alerts.retain(|a| !gone.contains(&a.repo_id));
        self.pull_requests.retain(|p| !gone.contains(&p.repo_id));
        let runs: HashSet<RunId> = self
            .runs
            .iter()
            .filter(|run| gone.contains(&run.repo_id))
            .map(|run| run.id)
            .collect();
        self.jobs.retain(|job| !runs.contains(&job.run_id));
        self.runs.retain(|run| !gone.contains(&run.repo_id));
        self.deployments.retain(|d| !gone.contains(&d.repo_id));
        self.states.retain(|(repo, _), _| !gone.contains(repo));
        self.failures.retain(|(repo, _), _| !gone.contains(repo));
    }

    fn clear(&mut self, repo: RepoId, resource: RepoResource) {
        let secret = |a: &Alert| matches!(a.kind, AlertKind::SecretScanning { .. });
        match resource {
            RepoResource::DependabotAlerts => {
                self.alerts.retain(|a| a.repo_id != repo || secret(a));
            }
            RepoResource::SecretAlerts => {
                self.alerts.retain(|a| a.repo_id != repo || !secret(a));
            }
            RepoResource::PullRequests => self.pull_requests.retain(|p| p.repo_id != repo),
            RepoResource::Runs => self.runs.retain(|run| run.repo_id != repo),
            RepoResource::Deployments => self.deployments.retain(|d| d.repo_id != repo),
        }
    }
}

#[derive(Default)]
pub struct FakeData(pub Mutex<Db>);

impl FakeData {
    /// El cerrojo dura lo que dura `f`.
    fn with<R>(&self, f: impl FnOnce(&mut Db) -> R) -> R {
        f(&mut lock(&self.0))
    }
}

impl UpdateStore for FakeData {
    async fn update_record(&self, _ctx: &Context) -> Result<Option<UpdateRecord>, DataError> {
        Ok(lock(&self.0).update.clone())
    }

    async fn save_update_record(
        &self,
        _ctx: &Context,
        record: &UpdateRecord,
    ) -> Result<(), DataError> {
        lock(&self.0).update = Some(record.clone());
        Ok(())
    }
}

impl DataRepository for FakeData {
    async fn accounts(&self, _ctx: &Context) -> Result<Vec<Account>, DataError> {
        Ok(lock(&self.0).accounts.clone())
    }

    async fn save_account(&self, _ctx: &Context, account: &Account) -> Result<(), DataError> {
        self.with(|db| {
            if db.fail_save_account {
                return Err(DataError);
            }
            db.accounts.retain(|known| known.id != account.id);
            db.accounts.push(account.clone());
            Ok(())
        })
    }

    async fn update_account(&self, _ctx: &Context, account: &Account) -> Result<(), DataError> {
        self.with(|db| {
            if let Some(known) = db.accounts.iter_mut().find(|known| known.id == account.id) {
                *known = account.clone();
            }
            Ok(())
        })
    }

    async fn delete_account(&self, _ctx: &Context, account: AccountId) -> Result<(), DataError> {
        self.with(|db| {
            let gone = db
                .repos
                .iter()
                .filter(|repo| repo.account_id == account)
                .map(|repo| repo.id)
                .collect();
            db.forget(&gone);
            db.accounts.retain(|known| known.id != account);
            db.sync.retain(|state| state.account_id != account);
            Ok(())
        })
    }

    async fn repos(&self, _ctx: &Context) -> Result<Vec<Repo>, DataError> {
        Ok(lock(&self.0).repos.clone())
    }

    async fn replace_repos(
        &self,
        _ctx: &Context,
        account: AccountId,
        repos: &[Repo],
    ) -> Result<(), DataError> {
        self.with(|db| {
            if !db.accounts.iter().any(|known| known.id == account) {
                return Ok(());
            }
            let gone = db
                .repos
                .iter()
                .filter(|old| {
                    old.account_id == account && !repos.iter().any(|new| new.id == old.id)
                })
                .map(|repo| repo.id)
                .collect();
            db.forget(&gone);
            db.repos.retain(|repo| repo.account_id != account);
            db.repos.extend_from_slice(repos);
            Ok(())
        })
    }

    async fn save_repo_data(
        &self,
        _ctx: &Context,
        repo: RepoId,
        update: RepoUpdate,
        at: Timestamp,
    ) -> Result<(), DataError> {
        self.with(|db| {
            if !db.repos.iter().any(|known| known.id == repo) {
                return Ok(());
            }
            let (resource, state) = match &update {
                RepoUpdate::DependabotAlerts(_) => {
                    (RepoResource::DependabotAlerts, RepoDataState::Synced)
                }
                RepoUpdate::SecretAlerts(_) => (RepoResource::SecretAlerts, RepoDataState::Synced),
                RepoUpdate::PullRequests(_) => (RepoResource::PullRequests, RepoDataState::Synced),
                RepoUpdate::Runs(_) => (RepoResource::Runs, RepoDataState::Synced),
                RepoUpdate::Deployments(_) => (RepoResource::Deployments, RepoDataState::Synced),
                RepoUpdate::NoPermission(resource) => (*resource, RepoDataState::NoPermission),
                RepoUpdate::Unavailable(resource) => (*resource, RepoDataState::Unavailable),
            };
            let updated_at = if state == RepoDataState::NoPermission {
                db.states
                    .get(&(repo, resource))
                    .and_then(|&(_, updated_at)| updated_at)
            } else {
                Some(at)
            };
            db.states.insert((repo, resource), (state, updated_at));
            if state != RepoDataState::NoPermission {
                db.clear(repo, resource);
                db.failures.remove(&(repo, resource));
            }
            match update {
                RepoUpdate::DependabotAlerts(items) | RepoUpdate::SecretAlerts(items) => {
                    db.alerts.extend(items);
                }
                RepoUpdate::PullRequests(items) => db.pull_requests.extend(items),
                RepoUpdate::Runs(items) => db.runs.extend(items),
                RepoUpdate::Deployments(items) => db.deployments.extend(items),
                RepoUpdate::NoPermission(_) | RepoUpdate::Unavailable(_) => {}
            }
            Ok(())
        })
    }

    async fn repo_data_states(&self, _ctx: &Context) -> Result<Vec<RepoDataStatus>, DataError> {
        self.with(|db| {
            Ok(db
                .states
                .iter()
                .map(|(&(repo, resource), &(state, updated_at))| RepoDataStatus {
                    repo,
                    resource,
                    state,
                    updated_at,
                })
                .collect())
        })
    }

    async fn repo_failures(&self, _ctx: &Context) -> Result<Vec<RepoFailure>, DataError> {
        self.with(|db| {
            Ok(db
                .failures
                .iter()
                .map(|(&(repo, resource), &failure)| RepoFailure {
                    repo,
                    resource,
                    failure,
                })
                .collect())
        })
    }

    async fn save_repo_failures(
        &self,
        _ctx: &Context,
        items: &[(RepoId, RepoResource)],
        failure: SyncFailure,
    ) -> Result<(), DataError> {
        self.with(|db| {
            for &(repo, resource) in items {
                if db.repos.iter().any(|known| known.id == repo) {
                    db.failures.insert((repo, resource), failure);
                }
            }
            Ok(())
        })
    }

    async fn run_activity(&self, _ctx: &Context) -> Result<Vec<RunActivity>, DataError> {
        self.with(|db| {
            let mut activity: BTreeMap<RepoId, RunActivity> = BTreeMap::new();
            for run in &db.runs {
                let entry = activity.entry(run.repo_id).or_insert(RunActivity {
                    repo: run.repo_id,
                    running: false,
                    latest_start: None,
                });
                entry.running |= matches!(run.status, RunStatus::Queued | RunStatus::InProgress);
                entry.latest_start = entry.latest_start.max(run.started_at);
            }
            Ok(activity.into_values().collect())
        })
    }

    async fn alerts(&self, _ctx: &Context) -> Result<Vec<Alert>, DataError> {
        Ok(lock(&self.0).alerts.clone())
    }

    async fn pull_requests(&self, _ctx: &Context) -> Result<Vec<PullRequest>, DataError> {
        Ok(lock(&self.0).pull_requests.clone())
    }

    async fn runs(&self, _ctx: &Context) -> Result<Vec<Run>, DataError> {
        Ok(lock(&self.0).runs.clone())
    }

    async fn deciding_runs(&self, _ctx: &Context) -> Result<Vec<Run>, DataError> {
        let state = lock(&self.0);
        let decides = |run: &&Run| {
            let mut repos = state.repos.iter();
            let mut pulls = state.pull_requests.iter();
            repos.any(|repo| repo.id == run.repo_id && repo.default_branch == run.branch)
                || pulls.any(|pull| pull.repo_id == run.repo_id && pull.sha == run.sha)
        };
        Ok(state.runs.iter().filter(decides).cloned().collect())
    }

    async fn repo_runs(&self, _ctx: &Context, repo: RepoId) -> Result<Vec<Run>, DataError> {
        let runs = &lock(&self.0).runs;
        Ok(runs
            .iter()
            .filter(|run| run.repo_id == repo)
            .cloned()
            .collect())
    }

    async fn deployments(&self, _ctx: &Context) -> Result<Vec<Deployment>, DataError> {
        Ok(lock(&self.0).deployments.clone())
    }

    async fn jobs(&self, _ctx: &Context, run: RunId) -> Result<CachedJobs, DataError> {
        self.with(|db| {
            Ok(CachedJobs {
                jobs: db
                    .jobs
                    .iter()
                    .filter(|j| j.run_id == run)
                    .cloned()
                    .collect(),
                updated_at: db.jobs_updated_at.get(&run).copied(),
            })
        })
    }

    async fn save_jobs(
        &self,
        _ctx: &Context,
        run: RunId,
        jobs: &[Job],
        at: Timestamp,
    ) -> Result<(), DataError> {
        self.with(|db| {
            if !db.runs.iter().any(|known| known.id == run) {
                return Ok(());
            }
            db.jobs_updated_at.insert(run, at);
            db.jobs.retain(|job| job.run_id != run);
            db.jobs.extend_from_slice(jobs);
            Ok(())
        })
    }

    async fn sync_states(&self, _ctx: &Context) -> Result<Vec<SyncState>, DataError> {
        Ok(lock(&self.0).sync.clone())
    }

    async fn save_sync_state(&self, _ctx: &Context, state: SyncState) -> Result<(), DataError> {
        self.with(|db| {
            if !db.accounts.iter().any(|known| known.id == state.account_id) {
                return Ok(());
            }
            db.sync
                .retain(|s| (s.account_id, s.resource) != (state.account_id, state.resource));
            db.sync.push(state);
            Ok(())
        })
    }
}

#[derive(Default)]
pub struct FakeConfig {
    pub rules: Mutex<LabelRules>,
    pub broken: Mutex<bool>,
    pub preferences: Mutex<Preferences>,
}

impl ConfigRepository for FakeConfig {
    async fn label_rules(&self, _ctx: &Context) -> Result<LabelRules, ConfigError> {
        if *lock(&self.broken) {
            return Err(ConfigError);
        }
        Ok(lock(&self.rules).clone())
    }

    async fn preferences(&self, _ctx: &Context) -> Result<Preferences, ConfigError> {
        Ok(lock(&self.preferences).clone())
    }
}

pub struct FakeClock(pub Mutex<i64>);

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        Timestamp(*lock(&self.0))
    }
}

/// Lo decidido y lo avisado, en memoria. Con `broken` no se puede leer ni escribir.
#[derive(Default)]
pub struct FakeLocal {
    pub triage: Mutex<Triage>,
    pub memory: Mutex<NoticeMemory>,
    pub broken: Mutex<bool>,
    pub expirations: Mutex<Vec<Expiration>>,
    pub planning: Mutex<Planning>,
    pub actions: Mutex<Vec<ActionEntry>>,
}

impl FakeLocal {
    fn check(&self) -> Result<(), DataError> {
        if *lock(&self.broken) {
            return Err(DataError);
        }
        Ok(())
    }
}

impl TriageStore for FakeLocal {
    async fn triage(&self, _ctx: &Context) -> Result<Triage, DataError> {
        self.check()?;
        Ok(lock(&self.triage).clone())
    }

    async fn update_triage<T: Send>(
        &self,
        _ctx: &Context,
        change: impl FnOnce(&mut Triage) -> T + Send,
    ) -> Result<T, DataError> {
        self.check()?;
        Ok(change(&mut lock(&self.triage)))
    }
}

impl RemoteJournal for FakeLocal {
    fn begin(&self, mut entry: ActionEntry) -> Result<u64, DataError> {
        self.check()?;
        let mut actions = lock(&self.actions);
        entry.id = actions.len() as u64 + 1;
        actions.push(entry);
        Ok(actions.len() as u64)
    }

    fn finish(
        &self,
        id: u64,
        outcome: ActionOutcome,
        target: Option<u64>,
    ) -> Result<(), DataError> {
        self.check()?;
        if let Some(found) = lock(&self.actions).iter_mut().find(|entry| entry.id == id) {
            found.outcome = outcome;
            found.target = found.target.or(target);
        }
        Ok(())
    }

    fn entries(&self) -> Result<Vec<ActionEntry>, DataError> {
        self.check()?;
        Ok(lock(&self.actions).clone())
    }
}

impl ExpirationStore for FakeLocal {
    async fn expirations(&self, _ctx: &Context) -> Result<Vec<Expiration>, DataError> {
        self.check()?;
        Ok(lock(&self.expirations).clone())
    }

    async fn update_expirations<T: Send>(
        &self,
        _ctx: &Context,
        change: impl FnOnce(&mut Vec<Expiration>) -> T + Send,
    ) -> Result<T, DataError> {
        self.check()?;
        Ok(change(&mut lock(&self.expirations)))
    }
}

impl PlanningStore for FakeLocal {
    async fn planning(&self, _ctx: &Context) -> Result<Planning, DataError> {
        self.check()?;
        Ok(lock(&self.planning).clone())
    }

    async fn update_planning<T: Send>(
        &self,
        _ctx: &Context,
        change: impl FnOnce(&mut Planning) -> T + Send,
    ) -> Result<T, DataError> {
        self.check()?;
        Ok(change(&mut lock(&self.planning)))
    }
}

impl AuditStore for FakeData {
    async fn audit_facts(&self, _ctx: &Context) -> Result<Vec<(RepoId, AuditFacts)>, DataError> {
        Ok(lock(&self.0)
            .audits
            .iter()
            .map(|(repo, facts)| (*repo, facts.clone()))
            .collect())
    }

    async fn save_audit_facts(
        &self,
        _ctx: &Context,
        repo: RepoId,
        facts: &AuditFacts,
    ) -> Result<(), DataError> {
        lock(&self.0).audits.insert(repo, facts.clone());
        Ok(())
    }
}

impl AuditSource for FakeGitHub {
    async fn audit(
        &self,
        repo: &Repo,
        _known: Option<&AuditFacts>,
        _token: &SecretString,
    ) -> Result<AuditReading, FetchError> {
        let mut remote = lock(&self.0);
        remote.audited.push(repo.name.clone());
        match remote.audit_error {
            Some(error) => Err(error),
            None => Ok(AuditReading {
                contents: Contents::Empty,
                protection: Protection::Unprotected,
            }),
        }
    }
}

impl NoticeStore for FakeLocal {
    async fn notice_memory(&self, _ctx: &Context) -> Result<NoticeMemory, DataError> {
        self.check()?;
        Ok(lock(&self.memory).clone())
    }

    async fn save_notice_memory(
        &self,
        _ctx: &Context,
        memory: &NoticeMemory,
    ) -> Result<(), DataError> {
        self.check()?;
        memory.clone_into(&mut lock(&self.memory));
        Ok(())
    }
}

/// La aplicación completa montada sobre los falsos.
pub struct World {
    pub ctx: Context,
    pub github: FakeGitHub,
    pub secrets: FakeSecrets,
    pub data: FakeData,
    pub config: FakeConfig,
    pub clock: FakeClock,
    pub local: FakeLocal,
}

impl World {
    pub fn new() -> Self {
        Self {
            ctx: Context::local(),
            github: FakeGitHub::default(),
            secrets: FakeSecrets::default(),
            data: FakeData::default(),
            config: FakeConfig::default(),
            clock: FakeClock(Mutex::new(10_000_000)),
            local: FakeLocal::default(),
        }
    }

    /// Dos cuentas conectadas y sincronizadas, con un repositorio cada una.
    pub fn synced() -> Self {
        let world = Self::new();
        world.add_owner(1, "example-user");
        world.add_owner(2, "example-org");
        world.remote().repos = vec![
            repo(10, 1, "example-user", "alpha"),
            repo(20, 2, "example-org", "beta"),
        ];
        assert!(world.connect("example-user").is_ok());
        assert!(world.connect("example-org").is_ok());
        assert!(world.sync().is_ok());
        world.remote().calls.clear();
        world
    }

    pub fn remote(&self) -> MutexGuard<'_, Remote> {
        lock(&self.github.0)
    }

    pub fn db(&self) -> MutexGuard<'_, Db> {
        lock(&self.data.0)
    }

    pub fn keyring(&self) -> MutexGuard<'_, Keyring> {
        lock(&self.secrets.0)
    }

    pub fn rules(&self) -> MutexGuard<'_, LabelRules> {
        lock(&self.config.rules)
    }

    pub fn hide(&self, owner: &str) {
        lock(&self.config.preferences)
            .hidden_owners
            .0
            .push(owner.to_owned());
    }

    pub fn advance(&self, secs: i64) {
        *lock(&self.clock.0) += secs;
    }

    pub fn add_owner(&self, id: u64, owner: &str) {
        self.remote().identities.insert(
            owner.to_owned(),
            Identity {
                id: AccountId(id),
                owner: owner.to_owned(),
                owner_type: OwnerType::User,
                expires_at: None,
                access: AccessState::Granted,
            },
        );
    }

    pub fn connect(&self, owner: &str) -> Result<ConnectedAccount, AppError> {
        let use_case = ConnectAccount {
            identity: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
        };
        block_on(use_case.execute(&self.ctx, owner, token()))
    }

    pub fn disconnect(&self, ctx: &Context) -> Result<(), AppError> {
        let use_case = DisconnectAccount {
            secrets: &self.secrets,
            data: &self.data,
        };
        block_on(use_case.execute(ctx))
    }

    pub fn sync(&self) -> Result<SyncReport, AppError> {
        let use_case = SyncData {
            identity: &self.github,
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
        };
        block_on(use_case.execute(&self.ctx))
    }

    /// Una pasada parcial: descubrimiento de esas cuentas y esos datos.
    pub fn sync_only(&self, discover: &[u64], items: &[(u64, RepoResource)]) {
        let use_case = SyncData {
            identity: &self.github,
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
        };
        let scope = SyncScope {
            discover: discover.iter().map(|&id| AccountId(id)).collect(),
            items: items
                .iter()
                .map(|&(repo, resource)| (RepoId(repo), resource))
                .collect(),
        };
        assert!(block_on(use_case.execute_only(&self.ctx, &scope)).is_ok());
    }

    /// Las fuentes de una cuenta cuyo último intento no salió bien.
    pub fn failing(&self, account: u64) -> Vec<Resource> {
        let inbox = self.today(&self.ctx);
        assert!(inbox.is_ok());
        inbox
            .map_or_else(|_| Vec::new(), |inbox| inbox.sources)
            .iter()
            .filter(|s| s.account_id == AccountId(account) && !s.last_attempt_succeeded())
            .map(|s| s.resource)
            .collect()
    }

    pub fn today(&self, ctx: &Context) -> Result<TodayInbox, AppError> {
        let use_case = GetTodayInbox {
            triage: &self.local,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
        };
        block_on(use_case.execute(ctx, MAX_AGE))
    }

    pub fn health(&self, ctx: &Context) -> Result<Vec<RepoOverview>, AppError> {
        let use_case = ListRepoHealth {
            data: &self.data,
            config: &self.config,
        };
        block_on(use_case.execute(ctx))
    }

    pub fn deployments(&self, ctx: &Context) -> Result<Vec<RepoDeployments>, AppError> {
        let use_case = ListDeployments {
            data: &self.data,
            config: &self.config,
        };
        block_on(use_case.execute(ctx))
    }

    pub fn watch(
        &self,
        only: Option<&[RepoId]>,
    ) -> Result<pluton_application::CiSnapshot, AppError> {
        let use_case = WatchCi {
            ci: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
        };
        block_on(use_case.execute(&self.ctx, only))
    }

    pub fn detail(&self, repo: u64, run: u64) -> Result<pluton_application::RunDetail, AppError> {
        let use_case = GetRunDetail {
            ci: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
        };
        block_on(use_case.execute(&self.ctx, RepoId(repo), RunId(run)))
    }

    /// El registro del paso 1 del trabajo 7 de la ejecución 1.
    pub fn log(&self, repo: u64) -> Result<pluton_application::StepLog, AppError> {
        let use_case = ReadStepLog {
            ci: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
        };
        let wanted = StepRef {
            repo: RepoId(repo),
            run: RunId(1),
            job: JobId(7),
            step: 1,
        };
        block_on(use_case.execute(&self.ctx, wanted))
    }
}

impl pluton_application::ports::InstallationSource for FakeGitHub {
    async fn installations(
        &self,
        _token: &SecretString,
    ) -> Result<Vec<pluton_application::ports::AppInstallation>, FetchError> {
        Ok(Vec::new())
    }
}
