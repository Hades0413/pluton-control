//! Lo que se pide solo al mirar una ejecución o el grafo de ramas. Solo caché en memoria; los textos salen de aquí ya
//! tapados.

use std::time::Duration;

use pluton_application::ports::{FetchError, InsightSource};
use pluton_domain::ci::{RunStatus, duration_between};
use pluton_domain::commit::{CommitDetail, is_commit_sha};
use pluton_domain::detail::{MAX_DESCRIPTION, MAX_TITLE, NoCode};
use pluton_domain::graph::{BRANCH_COMMITS, BranchHead, BranchList, Commit};
use pluton_domain::id::{JobId, RunId};
use pluton_domain::insight::{
    Annotation, AnnotationLevel, HISTORY, HistoryRun, MAX_ANNOTATION_MESSAGE, RunInfo,
    WorkflowRead, WorkflowSource, workflow_path,
};
use pluton_domain::mask;
use pluton_domain::profile::RepoProfile;
use pluton_domain::repo::Repo;
use pluton_domain::text::plain;
use secrecy::SecretString;
use serde::Deserialize;

use super::GitHubClient;
use super::details::{File, changed_files};
use super::dto::{Login, Retained};
use super::sources::{optional_timestamp, status};
use super::transport::{PER_PAGE, Payload, RAW, Target};
use super::{redact, workflow};

/// Cuánto vale lo pedido sin volver a preguntar.
pub(super) const MAX_AGE: Duration = Duration::from_secs(60);
/// Un flujo más grande no se lee.
const MAX_WORKFLOW: usize = 256 * 1024;

macro_rules! retained {
    ($($type:ty { $($field:ident),+ })+) => {
        $(impl Retained for $type {
            fn heap(&self) -> usize {
                let Self { $($field),+ } = self;
                0 $(+ $field.heap())+
            }
        })+
    };
}

#[derive(Deserialize)]
struct Run {
    id: u64,
    display_title: Option<String>,
    #[serde(default, rename = "run_number")]
    number: u32,
    #[serde(default, rename = "run_attempt")]
    attempt: u32,
    path: Option<String>,
    workflow_id: u64,
    head_branch: Option<String>,
    head_sha: String,
    head_commit: Option<HeadCommit>,
    #[serde(default)]
    pull_requests: Vec<PullLink>,
    status: Option<String>,
    conclusion: Option<String>,
    #[serde(rename = "run_started_at")]
    started_at: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
}

#[derive(Deserialize)]
struct Flow {
    workflow_runs: Vec<Run>,
}

/// Sin el correo: no se lee.
#[derive(Deserialize)]
struct Signature {
    name: Option<String>,
    date: Option<String>,
}

#[derive(Deserialize)]
struct HeadCommit {
    message: Option<String>,
    author: Option<Signature>,
}

#[derive(Deserialize)]
struct PullLink {
    number: u32,
    base: Option<Base>,
}

#[derive(Deserialize)]
struct Base {
    repo: Option<BaseRepo>,
}

#[derive(Deserialize)]
struct BaseRepo {
    id: u64,
}

#[derive(Deserialize)]
struct CheckAnnotation {
    path: Option<String>,
    start_line: Option<u32>,
    annotation_level: Option<String>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
    #[serde(default)]
    protected: Option<bool>,
    commit: Sha,
}

#[derive(Deserialize)]
struct Sha {
    sha: String,
}

#[derive(Deserialize)]
pub(super) struct ListedCommit {
    sha: String,
    #[serde(default)]
    parents: Vec<Sha>,
    commit: CommitData,
    /// La cuenta de GitHub; `null` si ya no existe.
    author: Option<Login>,
}

#[derive(Deserialize)]
struct Tag {
    name: String,
    commit: Sha,
}

/// Cuánto de un mensaje se mira.
const MAX_MESSAGE: usize = 64 * 1024;

/// El mensaje, tapado nada más leerlo: la caché en memoria no llega a tener el original.
#[derive(Default, Deserialize)]
#[serde(from = "Option<String>")]
struct Message {
    title: String,
    body: String,
    truncated: bool,
}

impl From<Option<String>> for Message {
    fn from(raw: Option<String>) -> Self {
        let mut raw = raw.unwrap_or_default();
        let cut = raw.floor_char_boundary(MAX_MESSAGE);
        let long = cut < raw.len();
        raw.truncate(cut);
        let (first, rest) = raw.split_once('\n').unwrap_or((&raw, ""));
        let (body, truncated) = plain(&mask::free_text(rest.trim()), MAX_DESCRIPTION);
        Self {
            title: first_line(Some(first)).unwrap_or_default(),
            body,
            truncated: truncated || long,
        }
    }
}

#[derive(Deserialize)]
struct Verification {
    verified: Option<bool>,
}

#[derive(Deserialize)]
struct FullCommit {
    #[serde(default)]
    message: Message,
    author: Option<Signature>,
    committer: Option<Signature>,
    verification: Option<Verification>,
}

#[derive(Deserialize)]
struct Stats {
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
}

#[derive(Deserialize)]
struct SingleCommit {
    sha: String,
    #[serde(default)]
    parents: Vec<Sha>,
    commit: FullCommit,
    author: Option<Login>,
    stats: Option<Stats>,
    #[serde(default)]
    files: Vec<File>,
}

#[derive(Deserialize)]
struct CommitData {
    message: Option<String>,
    author: Option<Signature>,
    committer: Option<Signature>,
}

retained! {
    Run {
        id, display_title, number, attempt, path, workflow_id, head_branch, head_sha, head_commit,
        pull_requests, status, conclusion, started_at, created_at, updated_at
    }
    Flow { workflow_runs }
    Signature { name, date }
    HeadCommit { message, author }
    PullLink { number, base }
    Base { repo }
    BaseRepo { id }
    CheckAnnotation { path, start_line, annotation_level, message }
    Branch { name, protected, commit }
    Sha { sha }
    ListedCommit { sha, parents, commit, author }
    CommitData { message, author, committer }
    Tag { name, commit }
    Message { title, body, truncated }
    Verification { verified }
    FullCommit { message, author, committer, verification }
    Stats { additions, deletions }
    SingleCommit { sha, parents, commit, author, stats, files }
}

impl Payload for SingleCommit {}
impl Payload for Run {}
impl Payload for Flow {}

/// La primera línea, sin credenciales ni correos; `None` si queda vacía.
pub(super) fn first_line(text: Option<&str>) -> Option<String> {
    let line = text?.lines().next()?;
    Some(plain(&mask::free_text(line), MAX_TITLE).0).filter(|line| !line.is_empty())
}

fn run_info(repo: &Repo, raw: &Run) -> RunInfo {
    let commit = raw.head_commit.as_ref();
    RunInfo {
        title: first_line(raw.display_title.as_deref()).unwrap_or_default(),
        number: raw.number,
        attempt: raw.attempt,
        workflow_path: raw.path.as_deref().and_then(workflow_path),
        workflow_id: raw.workflow_id,
        branch: raw.head_branch.clone().unwrap_or_default(),
        sha: raw.head_sha.clone(),
        commit_message: first_line(commit.and_then(|commit| commit.message.as_deref())),
        author: first_line(
            commit
                .and_then(|commit| commit.author.as_ref())
                .and_then(|author| author.name.as_deref()),
        ),
        // En una copia, GitHub incluye los PR hacia el original: no son de aquí.
        pull_request: raw
            .pull_requests
            .iter()
            .find(|pull| {
                let base = pull.base.as_ref().and_then(|base| base.repo.as_ref());
                base.is_none_or(|base| base.id == repo.id.0)
            })
            .map(|pull| pull.number),
    }
}

fn history_run(raw: &Run) -> HistoryRun {
    let status = status(raw.status.as_deref(), raw.conclusion.as_deref());
    let started_at = optional_timestamp(raw.started_at.as_deref().or(raw.created_at.as_deref()));
    // Como en el resto de la app: `updated_at` solo vale si da una duración creíble.
    let duration = started_at
        .zip(optional_timestamp(raw.updated_at.as_deref()))
        .filter(|_| matches!(status, RunStatus::Completed(_)))
        .and_then(|(from, to)| duration_between(from, to))
        .filter(|duration| !duration.is_zero());
    HistoryRun {
        run: RunId(raw.id),
        status,
        title: first_line(raw.display_title.as_deref()).unwrap_or_default(),
        sha: raw.head_sha.clone(),
        started_at,
        duration,
    }
}

fn annotation(job: JobId, raw: &CheckAnnotation) -> Annotation {
    let message = mask::free_text(raw.message.as_deref().unwrap_or_default());
    Annotation {
        job,
        level: match raw.annotation_level.as_deref() {
            Some("notice") => AnnotationLevel::Notice,
            Some("warning") => AnnotationLevel::Warning,
            _ => AnnotationLevel::Failure,
        },
        path: raw
            .path
            .as_deref()
            .map(|path| plain(&mask::path(path), MAX_TITLE).0)
            .filter(|path| !path.is_empty()),
        line: raw.start_line.filter(|&line| line > 0),
        message: plain(&message, MAX_ANNOTATION_MESSAGE).0,
    }
}

pub(super) fn commit(raw: &ListedCommit) -> Option<Commit> {
    let data = &raw.commit;
    let author = raw
        .author
        .as_ref()
        .map(|user| user.login.as_str())
        .or_else(|| data.author.as_ref()?.name.as_deref());
    is_commit_sha(&raw.sha).then(|| Commit {
        sha: raw.sha.clone(),
        parents: raw
            .parents
            .iter()
            .filter(|parent| is_commit_sha(&parent.sha))
            .map(|parent| parent.sha.clone())
            .collect(),
        message: first_line(data.message.as_deref()).unwrap_or_default(),
        author: first_line(author),
        date: optional_timestamp(
            data.committer
                .as_ref()
                .and_then(|signature| signature.date.as_deref()),
        ),
    })
}

fn commit_detail(raw: &SingleCommit, more_files: bool) -> CommitDetail {
    let data = &raw.commit;
    let author = raw
        .author
        .as_ref()
        .map(|user| user.login.as_str())
        .or_else(|| data.author.as_ref()?.name.as_deref());
    let stats = raw.stats.as_ref();
    CommitDetail {
        sha: raw.sha.clone(),
        title: data.message.title.clone(),
        body: data.message.body.clone(),
        body_truncated: data.message.truncated,
        author: first_line(author),
        committed_at: optional_timestamp(
            data.committer
                .as_ref()
                .and_then(|signature| signature.date.as_deref()),
        ),
        additions: stats.map_or(0, |stats| stats.additions),
        deletions: stats.map_or(0, |stats| stats.deletions),
        files: changed_files(&raw.files),
        more_files,
        verified: data.verification.as_ref().and_then(|found| found.verified),
        parents: raw
            .parents
            .iter()
            .filter(|parent| is_commit_sha(&parent.sha))
            .map(|parent| parent.sha.clone())
            .collect(),
    }
}

fn withheld(reason: NoCode) -> WorkflowSource {
    WorkflowSource {
        read: WorkflowRead::Unsupported,
        content: Err(reason),
    }
}

impl InsightSource for GitHubClient {
    async fn run_info(
        &self,
        repo: &Repo,
        run: RunId,
        token: &SecretString,
    ) -> Result<RunInfo, FetchError> {
        let run = run.0.to_string();
        let url = self.repo_url(repo, &["actions", "runs", &run], &[])?;
        let session = self.transport.session(token)?;
        let raw = session
            .fetch_single::<Run>(url, Target::Lookup, MAX_AGE, |run| {
                run.status.as_deref() != Some("completed")
            })
            .await?;
        Ok(run_info(repo, &raw.data))
    }

    async fn annotations(
        &self,
        repo: &Repo,
        job: JobId,
        token: &SecretString,
    ) -> Result<Vec<Annotation>, FetchError> {
        let id = job.0.to_string();
        let segments = ["check-runs", &id, "annotations"];
        let url = self.repo_url(repo, &segments, &[("per_page", "50")])?;
        let session = self.transport.session(token)?;
        let raw = session
            .fetch_single::<Vec<CheckAnnotation>>(url, Target::RepoData, MAX_AGE, |_| false)
            .await?;
        Ok(raw.data.iter().map(|raw| annotation(job, raw)).collect())
    }

    async fn workflow(
        &self,
        repo: &Repo,
        path: &str,
        commit: &str,
        token: &SecretString,
    ) -> Result<WorkflowSource, FetchError> {
        // Solo archivos de flujo, diga lo que diga quien llama.
        let path = workflow_path(path).ok_or(FetchError::Unavailable)?;
        let mut segments = vec!["contents"];
        segments.extend(path.split('/'));
        let url = self.repo_url(repo, &segments, &[("ref", commit)])?;
        let session = self.transport.session(token)?;
        let bytes = match session.fetch_private(url, RAW, MAX_WORKFLOW).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(withheld(NoCode::TooLarge)),
            Err(FetchError::Unavailable) => return Ok(withheld(NoCode::Gone)),
            Err(FetchError::NoPermission) => return Ok(withheld(NoCode::NoPermission)),
            Err(error) => return Err(error),
        };
        let content = redact::whole(&path, &bytes);
        let read = match content {
            Err(NoCode::Binary) => WorkflowRead::Unsupported,
            _ => workflow::outline(&bytes),
        };
        Ok(WorkflowSource { read, content })
    }

    async fn flow_runs(
        &self,
        repo: &Repo,
        workflow: u64,
        branch: &str,
        token: &SecretString,
    ) -> Result<Vec<HistoryRun>, FetchError> {
        let workflow = workflow.to_string();
        let limit = HISTORY.to_string();
        let mut query = vec![("per_page", limit.as_str())];
        if !branch.is_empty() {
            query.push(("branch", branch));
        }
        let segments = ["actions", "workflows", &workflow, "runs"];
        let url = self.repo_url(repo, &segments, &query)?;
        let session = self.transport.session(token)?;
        let flow = session
            .fetch_single::<Flow>(url, Target::Lookup, MAX_AGE, |flow| {
                flow.workflow_runs
                    .iter()
                    .any(|run| run.status.as_deref() != Some("completed"))
            })
            .await?;
        Ok(flow.data.workflow_runs.iter().map(history_run).collect())
    }

    async fn branches(&self, repo: &Repo, token: &SecretString) -> Result<BranchList, FetchError> {
        let limit = PER_PAGE.to_string();
        let url = self.repo_url(repo, &["branches"], &[("per_page", &limit)])?;
        let session = self.transport.session(token)?;
        let page = session
            .fetch_single::<Vec<Branch>>(url, Target::Query, MAX_AGE, |_| false)
            .await?;
        Ok(BranchList {
            branches: page
                .data
                .iter()
                .filter(|branch| is_commit_sha(&branch.commit.sha))
                .map(|branch| BranchHead {
                    name: branch.name.clone(),
                    sha: branch.commit.sha.clone(),
                    protected: branch.protected,
                })
                .collect(),
            more: page.next.is_some(),
        })
    }

    async fn commits(
        &self,
        repo: &Repo,
        from: &str,
        token: &SecretString,
    ) -> Result<Vec<Commit>, FetchError> {
        let limit = BRANCH_COMMITS.to_string();
        let query = [("sha", from), ("per_page", limit.as_str())];
        let url = self.repo_url(repo, &["commits"], &query)?;
        let session = self.transport.session(token)?;
        let page = session
            .fetch_single::<Vec<ListedCommit>>(url, Target::Lookup, MAX_AGE, |_| false)
            .await?;
        Ok(page.data.iter().filter_map(commit).collect())
    }

    async fn tags(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<Vec<(String, String)>, FetchError> {
        let limit = PER_PAGE.to_string();
        let url = self.repo_url(repo, &["tags"], &[("per_page", &limit)])?;
        let session = self.transport.session(token)?;
        let page = session
            .fetch_single::<Vec<Tag>>(url, Target::Query, MAX_AGE, |_| false)
            .await?;
        let tags = page.data.iter();
        Ok(tags
            .map(|tag| (tag.name.clone(), tag.commit.sha.clone()))
            .collect())
    }

    async fn commit_detail(
        &self,
        repo: &Repo,
        sha: &str,
        token: &SecretString,
    ) -> Result<CommitDetail, FetchError> {
        // El identificador va a la ruta: nada que no lo sea.
        if !is_commit_sha(sha) {
            return Err(FetchError::Unavailable);
        }
        let url = self.repo_url(repo, &["commits", sha], &[])?;
        let session = self.transport.session(token)?;
        let page = session
            .fetch_single::<SingleCommit>(url, Target::Lookup, MAX_AGE, |_| false)
            .await?;
        Ok(commit_detail(&page.data, page.next.is_some()))
    }

    async fn repo_profile(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<RepoProfile, FetchError> {
        self.profile(repo, token).await
    }
}
