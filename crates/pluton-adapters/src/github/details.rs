//! El detalle bajo demanda y la última versión publicada.
//!
//! Se guardan en la misma caché en memoria del transporte: recién pedidos no salen a la red; después se revalidan con
//! `ETag`. De un secreto se pide siempre `hide_secret=true` y ningún tipo tiene su campo ni el de los comentarios que
//! escriben las personas. El archivo que lo contiene solo se descarga para enseñar su fragmento: ni él ni el mensaje de
//! su commit entran en la caché, y salen de aquí ya tapados ([`super::redact`]).

use std::time::Duration;

use pluton_application::ports::{DetailSource, FetchError, PackageSource, ReleaseSource};
use pluton_domain::detail::{
    ChangedFile, CodeSnippet, DependencyAlertDetail, DependencyScope, DismissedReason, FileStatus,
    LocationKind, MAX_DESCRIPTION, MAX_TITLE, MergeState, Mergeable, NoCode, PullRequestDetail,
    PullState, Relationship, Resolution, SecretAlertDetail, SecretCode, SecretLocation, Validity,
};
use pluton_domain::diff::{Diff, DiffLine, cap_response};
use pluton_domain::link::GitHubUrl;
use pluton_domain::mask;
use pluton_domain::release::{
    MAX_NOTES, Package as ReleasePackage, Release, SUMS_NAME, sha256_hex, tag_version,
};
use pluton_domain::repo::Repo;
use pluton_domain::sync::SyncError;
use pluton_domain::text::plain;
use pluton_domain::time::Timestamp;
use secrecy::SecretString;
use serde::Deserialize;

use super::GitHubClient;
use super::diff;
use super::dto::Retained;
use super::redact::{self, Source, Span};
use super::sources::{alert_state, link, login, optional_timestamp, severity, timestamp};
use super::transport::{JSON, Payload, RAW, Session, Target, invalid};

/// Cuánto vale un detalle sin volver a preguntar.
const MAX_AGE: Duration = Duration::from_mins(2);
/// Las notas de versión se pueden pedir a mano: que insistir no gaste el límite anónimo (60 por hora).
const RELEASE_MAX_AGE: Duration = Duration::from_mins(1);
/// Dónde se publica la aplicación.
const APP_OWNER: &str = "Hades0413";
const APP_REPO: &str = "pluton-control";
const HIDE_SECRET: (&str, &str) = ("hide_secret", "true");
/// Veces que se relee un PR en el que no dejan de subir commits.
const MAX_PULL_TRIES: u32 = 3;
pub(super) const PAGE: (&str, &str) = ("per_page", "100");
/// Un archivo más grande no se descarga entero ni se enseña.
const MAX_FILE: usize = 512 * 1024;
const MAX_COMMIT: usize = 256 * 1024;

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
struct DependencyAlert {
    number: u32,
    state: Option<String>,
    dependency: Option<Dependency>,
    security_advisory: Option<Advisory>,
    security_vulnerability: Option<Vulnerability>,
    html_url: String,
    created_at: String,
    fixed_at: Option<String>,
    dismissed_at: Option<String>,
    dismissed_reason: Option<String>,
}

#[derive(Deserialize)]
struct Dependency {
    package: Option<Package>,
    manifest_path: Option<String>,
    scope: Option<String>,
    relationship: Option<String>,
}

#[derive(Deserialize)]
struct Package {
    ecosystem: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct Advisory {
    ghsa_id: Option<String>,
    cve_id: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    severity: Option<String>,
    cvss: Option<Cvss>,
    cvss_severities: Option<CvssSeverities>,
    published_at: Option<String>,
    updated_at: Option<String>,
}

#[derive(Deserialize)]
struct CvssSeverities {
    cvss_v3: Option<Cvss>,
    cvss_v4: Option<Cvss>,
}

#[derive(Deserialize)]
struct Cvss {
    score: Option<f64>,
    vector_string: Option<String>,
}

#[derive(Deserialize)]
struct Vulnerability {
    severity: Option<String>,
    vulnerable_version_range: Option<String>,
    first_patched_version: Option<PatchedVersion>,
}

#[derive(Deserialize)]
struct PatchedVersion {
    identifier: Option<String>,
}

/// Sin el campo `secret`: aunque GitHub lo enviara, se descarta al leer.
#[derive(Deserialize)]
struct SecretAlert {
    number: u32,
    state: Option<String>,
    resolution: Option<String>,
    validity: Option<String>,
    publicly_leaked: Option<bool>,
    secret_type: Option<String>,
    secret_type_display_name: Option<String>,
    provider: Option<String>,
    push_protection_bypassed: Option<bool>,
    push_protection_bypassed_at: Option<String>,
    multi_repo: Option<bool>,
    created_at: String,
    updated_at: Option<String>,
    resolved_at: Option<String>,
    html_url: String,
}

#[derive(Deserialize)]
struct Location {
    #[serde(rename = "type")]
    kind: String,
    details: Option<LocationDetails>,
}

#[derive(Deserialize)]
struct LocationDetails {
    path: Option<String>,
    start_line: Option<u32>,
    end_line: Option<u32>,
    commit_sha: Option<String>,
    html_url: Option<String>,
    blob_sha: Option<String>,
    start_column: Option<u32>,
    end_column: Option<u32>,
}

#[derive(Deserialize)]
struct Commit {
    message: Option<String>,
    author: Option<Signature>,
    committer: Option<Signature>,
}

/// Sin el correo: no se lee.
#[derive(Deserialize)]
struct Signature {
    name: Option<String>,
    date: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Pull {
    number: u32,
    title: String,
    user: Option<super::dto::Login>,
    state: Option<String>,
    #[serde(default)]
    pub(super) draft: bool,
    #[serde(default)]
    merged: bool,
    body: Option<String>,
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
    #[serde(default)]
    changed_files: u32,
    pub(super) head: super::dto::Head,
    pub(super) base: Base,
    pub(super) mergeable: Option<bool>,
    pub(super) mergeable_state: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    html_url: String,
}

#[derive(Deserialize)]
pub(super) struct Base {
    #[serde(rename = "ref")]
    pub(super) branch: String,
}

#[derive(Deserialize)]
struct RawFile {
    filename: String,
    previous_filename: Option<String>,
    status: Option<String>,
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
    patch: Option<String>,
}

/// Un archivo cambiado, tapado nada más leerlo: la caché en memoria no llega a tener el `patch` original.
#[derive(Deserialize)]
#[serde(from = "RawFile")]
pub(super) struct File(ChangedFile);

impl From<RawFile> for File {
    fn from(raw: RawFile) -> Self {
        let diff = diff::diff(&diff::Changed {
            path: &raw.filename,
            previous_path: raw.previous_filename.as_deref(),
            changes: raw.additions.saturating_add(raw.deletions),
            patch: raw.patch.as_deref(),
        });
        let path = |path: &str| line(&mask::path(path));
        Self(ChangedFile {
            path: path(&raw.filename),
            previous_path: raw
                .previous_filename
                .as_deref()
                .map(path)
                .filter(|path| !path.is_empty()),
            status: match raw.status.as_deref() {
                Some("added") => FileStatus::Added,
                Some("removed") => FileStatus::Removed,
                Some("renamed") => FileStatus::Renamed,
                Some("copied") => FileStatus::Copied,
                Some("changed") => FileStatus::Changed,
                Some("unchanged") => FileStatus::Unchanged,
                _ => FileStatus::Modified,
            },
            additions: raw.additions,
            deletions: raw.deletions,
            diff,
        })
    }
}

impl Retained for File {
    fn heap(&self) -> usize {
        let file = &self.0;
        let diff = match &file.diff {
            Diff::Lines { hunks, .. } => hunks
                .iter()
                .map(|hunk| {
                    let lines = hunk.lines.iter().map(|line| line.text.capacity());
                    hunk.header.capacity()
                        + hunk.lines.capacity() * size_of::<DiffLine>()
                        + lines.sum::<usize>()
                })
                .sum(),
            Diff::Withheld(_) => 0,
        };
        file.path.capacity() + file.previous_path.as_ref().map_or(0, String::capacity) + diff
    }
}

/// Los archivos de una respuesta, con el tope de líneas de la respuesta entera.
pub(super) fn changed_files(files: &[File]) -> Vec<ChangedFile> {
    let mut files: Vec<ChangedFile> = files.iter().map(|file| file.0.clone()).collect();
    cap_response(files.iter_mut().map(|file| &mut file.diff));
    files
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    body: Option<String>,
    html_url: String,
}

#[derive(Deserialize)]
struct PublishedRelease {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<PublishedAsset>,
}

#[derive(Deserialize)]
struct PublishedAsset {
    name: String,
    size: u64,
    state: String,
    digest: Option<String>,
}

retained! {
    PublishedRelease { draft, prerelease, assets }
    PublishedAsset { name, size, state, digest }
    DependencyAlert {
        number, state, dependency, security_advisory, security_vulnerability, html_url, created_at, fixed_at,
        dismissed_at, dismissed_reason
    }
    Dependency { package, manifest_path, scope, relationship }
    Package { ecosystem, name }
    Advisory { ghsa_id, cve_id, summary, description, severity, cvss, cvss_severities, published_at, updated_at }
    CvssSeverities { cvss_v3, cvss_v4 }
    Cvss { score, vector_string }
    Vulnerability { severity, vulnerable_version_range, first_patched_version }
    PatchedVersion { identifier }
    SecretAlert {
        number, state, resolution, validity, publicly_leaked, secret_type, secret_type_display_name, created_at,
        updated_at, resolved_at, html_url, provider, push_protection_bypassed, push_protection_bypassed_at,
        multi_repo
    }
    Location { kind, details }
    LocationDetails { path, start_line, end_line, commit_sha, html_url, blob_sha, start_column, end_column }
    Pull {
        number, title, user, state, draft, merged, body, additions, deletions, changed_files, head, base, mergeable,
        mergeable_state, created_at, updated_at, html_url
    }
    Base { branch }
    LatestRelease { tag_name, draft, prerelease, published_at, body, html_url }
}

impl Payload for DependencyAlert {}
impl Payload for SecretAlert {}
impl Payload for Pull {}
impl Payload for LatestRelease {}
impl Payload for PublishedRelease {}

fn line(text: &str) -> String {
    plain(text, MAX_TITLE).0
}

/// `None` si no viene o queda vacío.
fn optional(text: Option<&str>) -> Option<String> {
    text.map(line).filter(|text| !text.is_empty())
}

fn moment(text: Option<&str>) -> Option<Timestamp> {
    optional_timestamp(text)
}

/// La puntuación en décimas: la CVSS 4 si GitHub la tiene y, si no, la 3. Un cero es «sin puntuar».
fn cvss(advisory: &Advisory) -> (Option<u8>, Option<String>) {
    let severities = advisory.cvss_severities.as_ref();
    let candidates = [
        severities.and_then(|all| all.cvss_v4.as_ref()),
        severities.and_then(|all| all.cvss_v3.as_ref()),
        advisory.cvss.as_ref(),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(|cvss| {
            let score = cvss.score.filter(|score| *score > 0.0 && *score <= 10.0)?;
            // Sin conversiones con pérdida: la primera décima que alcanza la puntuación redondeada.
            let tenths = (1..=100_u8).find(|&tenths| f64::from(tenths) >= score * 10.0 - 0.5)?;
            Some((Some(tenths), optional(cvss.vector_string.as_deref())))
        })
        .unwrap_or_default()
}

fn dependency_detail(raw: &DependencyAlert) -> Result<DependencyAlertDetail, FetchError> {
    let dependency = raw.dependency.as_ref();
    let package = dependency.and_then(|dependency| dependency.package.as_ref());
    let advisory = raw.security_advisory.as_ref();
    let vulnerability = raw.security_vulnerability.as_ref();
    let level = vulnerability
        .and_then(|vulnerability| vulnerability.severity.as_deref())
        .or_else(|| advisory.and_then(|advisory| advisory.severity.as_deref()));
    let (description, description_truncated) = plain(
        advisory
            .and_then(|advisory| advisory.description.as_deref())
            .unwrap_or_default(),
        MAX_DESCRIPTION,
    );
    let (cvss_tenths, cvss_vector) = advisory.map_or_default(cvss);
    Ok(DependencyAlertDetail {
        number: raw.number,
        state: alert_state(raw.state.as_deref()),
        severity: severity(level),
        package: line(package.and_then(|p| p.name.as_deref()).unwrap_or_default()),
        ecosystem: line(
            package
                .and_then(|p| p.ecosystem.as_deref())
                .unwrap_or_default(),
        ),
        manifest_path: line(
            dependency
                .and_then(|d| d.manifest_path.as_deref())
                .unwrap_or_default(),
        ),
        scope: match dependency.and_then(|d| d.scope.as_deref()) {
            Some("runtime") => Some(DependencyScope::Runtime),
            Some("development") => Some(DependencyScope::Development),
            _ => None,
        },
        relationship: match dependency.and_then(|d| d.relationship.as_deref()) {
            Some("direct") => Some(Relationship::Direct),
            Some("transitive") => Some(Relationship::Transitive),
            _ => None,
        },
        vulnerable_range: optional(
            vulnerability.and_then(|v| v.vulnerable_version_range.as_deref()),
        ),
        patched_version: optional(
            vulnerability
                .and_then(|v| v.first_patched_version.as_ref())
                .and_then(|patched| patched.identifier.as_deref()),
        ),
        cve_id: optional(advisory.and_then(|a| a.cve_id.as_deref())),
        ghsa_id: optional(advisory.and_then(|a| a.ghsa_id.as_deref())),
        cvss_tenths,
        cvss_vector,
        summary: line(
            advisory
                .and_then(|a| a.summary.as_deref())
                .unwrap_or_default(),
        ),
        description,
        description_truncated,
        published_at: moment(advisory.and_then(|a| a.published_at.as_deref())),
        updated_at: moment(advisory.and_then(|a| a.updated_at.as_deref())),
        created_at: timestamp(&raw.created_at)?,
        fixed_at: moment(raw.fixed_at.as_deref()),
        dismissed_at: moment(raw.dismissed_at.as_deref()),
        dismissed_reason: raw.dismissed_reason.as_deref().map(|reason| match reason {
            "fix_started" => DismissedReason::FixStarted,
            "inaccurate" => DismissedReason::Inaccurate,
            "no_bandwidth" => DismissedReason::NoBandwidth,
            "not_used" => DismissedReason::NotUsed,
            "tolerable_risk" => DismissedReason::TolerableRisk,
            _ => DismissedReason::Other,
        }),
        url: link(&raw.html_url)?,
    })
}

fn location(raw: &Location) -> SecretLocation {
    let kind = match raw.kind.as_str() {
        "commit" => LocationKind::Commit,
        "wiki_commit" => LocationKind::WikiCommit,
        "actions_log" => LocationKind::ActionsLog,
        other if other.starts_with("issue_") => LocationKind::Issue,
        other if other.starts_with("discussion_") => LocationKind::Discussion,
        other if other.starts_with("pull_request_") => LocationKind::PullRequest,
        _ => LocationKind::Other,
    };
    let details = raw.details.as_ref();
    SecretLocation {
        kind,
        path: optional(details.and_then(|d| d.path.as_deref())),
        start_line: details.and_then(|d| d.start_line),
        end_line: details.and_then(|d| d.end_line),
        commit: optional(details.and_then(|d| d.commit_sha.as_deref())),
        url: details
            .and_then(|d| d.html_url.as_deref())
            .and_then(|url| GitHubUrl::parse(url).ok()),
    }
}

fn secret_detail(
    raw: &SecretAlert,
    locations: &[Location],
    more_locations: bool,
) -> Result<SecretAlertDetail, FetchError> {
    let secret_type = raw
        .secret_type_display_name
        .as_deref()
        .or(raw.secret_type.as_deref());
    Ok(SecretAlertDetail {
        number: raw.number,
        secret_type: line(secret_type.unwrap_or_default()),
        state: alert_state(raw.state.as_deref()),
        resolution: raw
            .resolution
            .as_deref()
            .map(|resolution| match resolution {
                "false_positive" => Resolution::FalsePositive,
                "wont_fix" => Resolution::WontFix,
                "revoked" => Resolution::Revoked,
                "used_in_tests" => Resolution::UsedInTests,
                "pattern_edited" => Resolution::PatternEdited,
                "pattern_deleted" => Resolution::PatternDeleted,
                "hidden_by_config" => Resolution::HiddenByConfig,
                _ => Resolution::Other,
            }),
        validity: raw.validity.as_deref().map(|validity| match validity {
            "active" => Validity::Active,
            "inactive" => Validity::Inactive,
            _ => Validity::Unknown,
        }),
        publicly_leaked: raw.publicly_leaked,
        provider: optional(raw.provider.as_deref()),
        push_protection_bypassed: raw.push_protection_bypassed,
        push_protection_bypassed_at: moment(raw.push_protection_bypassed_at.as_deref()),
        multi_repo: raw.multi_repo,
        created_at: timestamp(&raw.created_at)?,
        updated_at: moment(raw.updated_at.as_deref()),
        resolved_at: moment(raw.resolved_at.as_deref()),
        locations: locations.iter().map(location).collect(),
        more_locations,
        url: link(&raw.html_url)?,
    })
}

/// Mientras GitHub no sabe si se puede fusionar, se vuelve a preguntar.
fn computing(pull: &Pull) -> bool {
    pull.mergeable.is_none() && pull.state.as_deref() == Some("open")
}

pub(super) fn pull_state(raw: &Pull) -> PullState {
    match raw.state.as_deref() {
        _ if raw.merged => PullState::Merged,
        Some("closed") => PullState::Closed,
        _ => PullState::Open,
    }
}

fn pull_detail(
    raw: &Pull,
    files: &[File],
    more_files: bool,
) -> Result<PullRequestDetail, FetchError> {
    let (description, description_truncated) =
        plain(raw.body.as_deref().unwrap_or_default(), MAX_DESCRIPTION);
    Ok(PullRequestDetail {
        number: raw.number,
        title: line(&raw.title),
        author: line(&login(raw.user.as_ref())),
        state: pull_state(raw),
        draft: raw.draft,
        base_branch: line(&raw.base.branch),
        head_branch: line(&raw.head.branch),
        head_sha: raw.head.sha.clone(),
        description,
        description_truncated,
        additions: raw.additions,
        deletions: raw.deletions,
        changed_files: raw.changed_files,
        files: changed_files(files),
        more_files,
        mergeable: Mergeable::from_github(raw.mergeable),
        merge_state: MergeState::from_github(raw.mergeable_state.as_deref()),
        created_at: moment(raw.created_at.as_deref()),
        updated_at: moment(raw.updated_at.as_deref()),
        url: link(&raw.html_url)?,
    })
}

/// Un identificador de objeto de Git.
fn object_id(text: Option<&str>) -> Option<&str> {
    text.filter(|id| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn span(details: &LocationDetails) -> Option<Span> {
    Some(Span {
        start_line: details.start_line?,
        end_line: details.end_line?,
        start_column: details.start_column,
        end_column: details.end_column,
    })
}

impl GitHubClient {
    fn locations_url(&self, repo: &Repo, number: &str) -> Result<reqwest::Url, FetchError> {
        let segments = ["secret-scanning", "alerts", number, "locations"];
        self.repo_url(repo, &segments, &[PAGE, HIDE_SECRET])
    }

    /// Los datos del commit son un adorno: si no llegan, no falta el código. El mensaje puede llevar el secreto, así
    /// que tampoco se guarda.
    async fn commit(&self, session: &Session<'_>, repo: &Repo, commit: &str) -> Option<Commit> {
        let url = self.repo_url(repo, &["git", "commits", commit], &[]).ok()?;
        let body = session.fetch_private(url, JSON, MAX_COMMIT).await.ok()??;
        serde_json::from_slice(&body).ok()
    }
}

impl DetailSource for GitHubClient {
    async fn secret_code(
        &self,
        repo: &Repo,
        number: u32,
        location: u32,
        expand: u32,
        token: &SecretString,
    ) -> Result<SecretCode, FetchError> {
        let url = self.locations_url(repo, &number.to_string())?;
        let session = self.transport.session(token)?;
        let locations = session
            .fetch_single::<Vec<Location>>(url, Target::Lookup, MAX_AGE, |_| false)
            .await?;
        let wanted = usize::try_from(location)
            .ok()
            .and_then(|index| locations.data.get(index))
            .ok_or(FetchError::Unavailable)?;
        let withheld = |reason| Ok(SecretCode::Withheld(reason));
        if wanted.kind != "commit" {
            return withheld(NoCode::NotACommit);
        }
        let Some(details) = wanted.details.as_ref() else {
            return withheld(NoCode::Mismatch);
        };
        let (Some(path), Some(commit), Some(blob), Some(target)) = (
            details.path.as_deref(),
            object_id(details.commit_sha.as_deref()),
            object_id(details.blob_sha.as_deref()),
            span(details),
        ) else {
            return withheld(NoCode::Mismatch);
        };
        // Las demás ubicaciones del mismo contenido también se tapan.
        let others: Option<Vec<Span>> = locations
            .data
            .iter()
            .filter_map(|other| other.details.as_ref())
            .filter(|other| other.blob_sha.as_deref() == Some(blob))
            .map(span)
            .collect();
        let Some(others) = others else {
            return withheld(NoCode::Mismatch);
        };
        let info = self.commit(&session, repo, commit).await;
        let url = self.repo_url(repo, &["git", "blobs", blob], &[])?;
        // El texto sin tapar solo vive mientras dura esta función.
        let bytes = match session.fetch_private(url, RAW, MAX_FILE).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return withheld(NoCode::TooLarge),
            Err(FetchError::Unavailable) => return withheld(NoCode::Gone),
            Err(FetchError::NoPermission) => return withheld(NoCode::NoPermission),
            Err(error) => return Err(error),
        };
        let author = info.as_ref().and_then(|info| info.author.as_ref());
        let committer = info.as_ref().and_then(|info| info.committer.as_ref());
        let message = info.as_ref().and_then(|info| info.message.as_deref());
        let shown = match redact::snippet(&Source {
            path,
            bytes: &bytes,
            target,
            others: &others,
            title: message.and_then(|message| message.lines().next()),
            expand,
        }) {
            Ok(shown) => shown,
            Err(reason) => return withheld(reason),
        };
        Ok(SecretCode::Shown(CodeSnippet {
            path: line(path),
            commit: commit.to_owned(),
            title: shown.title,
            author: optional(author.and_then(|author| author.name.as_deref())),
            committed_at: moment(committer.and_then(|committer| committer.date.as_deref())),
            lines: shown.lines,
            more_lines: shown.more_lines,
        }))
    }

    async fn dependency_alert(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<DependencyAlertDetail, FetchError> {
        let number = number.to_string();
        let url = self.repo_url(repo, &["dependabot", "alerts", &number], &[])?;
        let session = self.transport.session(token)?;
        let alert = session
            .fetch_single::<DependencyAlert>(url, Target::Lookup, MAX_AGE, |_| false)
            .await?;
        dependency_detail(&alert.data)
    }

    async fn secret_alert(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<SecretAlertDetail, FetchError> {
        let number = number.to_string();
        let segments = ["secret-scanning", "alerts", &number];
        let url = self.repo_url(repo, &segments, &[HIDE_SECRET])?;
        let session = self.transport.session(token)?;
        let alert = session
            .fetch_single::<SecretAlert>(url, Target::Lookup, MAX_AGE, |_| false)
            .await?;
        let url = self.locations_url(repo, &number)?;
        let locations = session
            .fetch_single::<Vec<Location>>(url, Target::Lookup, MAX_AGE, |_| false)
            .await?;
        secret_detail(&alert.data, &locations.data, locations.next.is_some())
    }

    async fn pull_request(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<PullRequestDetail, FetchError> {
        let number = number.to_string();
        let about = self.repo_url(repo, &["pulls", &number], &[])?;
        let listing = self.repo_url(repo, &["pulls", &number, "files"], &[PAGE])?;
        let session = self.transport.session(token)?;
        let read =
            || session.fetch_single::<Pull>(about.clone(), Target::Lookup, MAX_AGE, computing);
        let mut pull = read().await?;
        let mut tries = 0;
        let files = loop {
            // Los archivos y el commit van juntos: si el PR se ha vuelto a leer, los guardados pueden ser de otro commit.
            if !pull.unchanged {
                session.expire(&listing);
            }
            let files = session
                .fetch_single::<Vec<File>>(listing.clone(), Target::Lookup, MAX_AGE, |_| false)
                .await?;
            if files.unchanged {
                break files;
            }
            // Y al revés: han podido subir algo entre una lectura y la otra. Si no, GitHub contesta «sin cambios».
            session.expire(&about);
            let again = read().await?;
            let same = again.data.head.sha == pull.data.head.sha;
            pull = again;
            if same {
                break files;
            }
            tries += 1;
            if tries == MAX_PULL_TRIES {
                return Err(FetchError::Failed(SyncError::InvalidResponse));
            }
        };
        let more = files.next.is_some() || pull.data.changed_files as usize > files.data.len();
        pull_detail(&pull.data, &files.data, more)
    }
}

/// Un `SHA256SUMS` son unas líneas.
const MAX_SUMS: u64 = 64 * 1024;

impl PackageSource for GitHubClient {
    async fn package(
        &self,
        version: &str,
        name: &str,
    ) -> Result<Option<ReleasePackage>, FetchError> {
        let tag = format!("v{version}");
        let segments = ["repos", APP_OWNER, APP_REPO, "releases", "tags", &tag];
        let url = self.transport.url(&segments, &[])?;
        let answer = self
            .transport
            .anonymous()
            .fetch_single::<PublishedRelease>(url, Target::Lookup, RELEASE_MAX_AGE, |_| false)
            .await;
        let release = match answer {
            Ok(page) => page.data,
            Err(FetchError::Unavailable) => return Ok(None),
            Err(error) => return Err(error),
        };
        if release.draft || release.prerelease {
            return Ok(None);
        }
        let published = |wanted: &str| {
            release
                .assets
                .iter()
                .find(|asset| asset.name == wanted && asset.state == "uploaded")
        };
        // Sin las sumas no habría con qué comprobarlo.
        if published(SUMS_NAME).is_none() {
            return Ok(None);
        }
        let Some(asset) = published(name) else {
            return Ok(None);
        };
        let digest = match asset.digest.as_deref() {
            None => None,
            // Uno que no se entiende no se ignora.
            Some(digest) => Some(
                digest
                    .strip_prefix("sha256:")
                    .and_then(sha256_hex)
                    .ok_or_else(invalid)?,
            ),
        };
        Ok(Some(ReleasePackage {
            version: version.to_owned(),
            name: name.to_owned(),
            size: asset.size,
            digest,
        }))
    }

    async fn sums(&self, version: &str) -> Result<String, FetchError> {
        let mut text = Vec::new();
        self.asset(version, SUMS_NAME, MAX_SUMS, |chunk| {
            text.extend_from_slice(chunk);
            true
        })
        .await?;
        String::from_utf8(text).map_err(|_| invalid())
    }

    async fn download(
        &self,
        version: &str,
        name: &str,
        max: u64,
        sink: impl FnMut(&[u8]) -> bool + Send,
    ) -> Result<(), FetchError> {
        self.asset(version, name, max, sink).await
    }
}

impl GitHubClient {
    async fn asset(
        &self,
        version: &str,
        name: &str,
        max: u64,
        sink: impl FnMut(&[u8]) -> bool + Send,
    ) -> Result<(), FetchError> {
        let tag = format!("v{version}");
        let segments = [APP_OWNER, APP_REPO, "releases", "download", &tag, name];
        self.transport.asset(&segments, max, sink).await
    }
}

impl ReleaseSource for GitHubClient {
    async fn latest_release(&self) -> Result<Option<Release>, FetchError> {
        let segments = ["repos", APP_OWNER, APP_REPO, "releases", "latest"];
        let url = self.transport.url(&segments, &[])?;
        let answer = self
            .transport
            .anonymous()
            .fetch_single::<LatestRelease>(url, Target::Lookup, RELEASE_MAX_AGE, |_| false)
            .await;
        let release = match answer {
            Ok(page) => page.data,
            // Aún no hay ninguna publicada.
            Err(FetchError::Unavailable) => return Ok(None),
            Err(error) => return Err(error),
        };
        if release.draft || release.prerelease {
            return Ok(None);
        }
        let (notes, notes_truncated) =
            plain(release.body.as_deref().unwrap_or_default(), MAX_NOTES);
        Ok(Some(Release {
            version: tag_version(&release.tag_name).ok_or_else(invalid)?,
            published_at: moment(release.published_at.as_deref()),
            notes,
            notes_truncated,
            url: link(&release.html_url)?,
        }))
    }
}
