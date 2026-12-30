use pluton_domain::access::Availability;
use pluton_domain::labels::{Label, LabelPolicy, LabelRules};
use pluton_domain::link::GitHubUrl;
use pluton_domain::repo::{AlertCounts, CiStatus, Repo, RepoFreshness, RepoHealth, Visibility};
use pluton_domain::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

mirror_enum!(VisibilityDto as "Visibility" from Visibility { Public, Private, Internal });
/// Viaja en los dos sentidos: la aplicación también etiqueta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Label")]
pub enum LabelDto {
    Work,
    Client,
}

impl From<Label> for LabelDto {
    fn from(label: Label) -> Self {
        match label {
            Label::Work => Self::Work,
            Label::Client => Self::Client,
        }
    }
}

impl From<LabelDto> for Label {
    fn from(label: LabelDto) -> Self {
        match label {
            LabelDto::Work => Self::Work,
            LabelDto::Client => Self::Client,
        }
    }
}
mirror_enum!(CiStatusDto as "CiStatus" from CiStatus { Passing, Broken, NoRuns });

/// «Sin permiso», «no disponible», «sin consultar» y un valor conocido (cero incluido) son estados distintos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", content = "value", rename_all = "camelCase")]
#[ts(export, rename = "Availability")]
pub enum AvailabilityDto<T> {
    Known(T),
    NoPermission,
    Unavailable,
    NotSynced,
}

impl<T, U: Into<T>> From<Availability<U>> for AvailabilityDto<T> {
    fn from(availability: Availability<U>) -> Self {
        match availability {
            Availability::Known(value) => Self::Known(value.into()),
            Availability::NoPermission => Self::NoPermission,
            Availability::Unavailable => Self::Unavailable,
            Availability::NotSynced => Self::NotSynced,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "LabelPolicy")]
#[serde(rename_all = "camelCase")]
pub struct LabelPolicyDto {
    pub read_only: bool,
    pub ai_excluded: bool,
    pub writes_need_opt_in: bool,
}

impl From<LabelPolicy> for LabelPolicyDto {
    fn from(policy: LabelPolicy) -> Self {
        Self {
            read_only: policy.read_only,
            ai_excluded: policy.ai_excluded,
            writes_need_opt_in: policy.writes_need_opt_in,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Repo")]
pub struct RepoDto {
    pub id: String,
    pub account_id: String,
    pub owner: String,
    pub name: String,
    pub visibility: VisibilityDto,
    pub default_branch: String,
    pub archived: bool,
    #[ts(type = "number | null")]
    pub last_activity: Option<i64>,
    pub labels: Vec<LabelDto>,
    pub policy: LabelPolicyDto,
    /// Portada en GitHub.
    pub url: Option<String>,
}

impl RepoDto {
    /// Las etiquetas salen de `labels.toml`. Los excluidos no deben llegar hasta aquí.
    #[must_use]
    pub fn new(repo: Repo, rules: &LabelRules) -> Self {
        let labels = rules.labels_for(&repo.owner, &repo.name);
        let url = GitHubUrl::repository(&repo.owner, &repo.name).map(GitHubUrl::into_string);
        Self {
            url,
            id: repo.id.0.to_string(),
            account_id: repo.account_id.0.to_string(),
            owner: repo.owner,
            name: repo.name,
            visibility: repo.visibility.into(),
            default_branch: repo.default_branch,
            archived: repo.archived,
            last_activity: repo.last_activity.map(|at| at.0),
            policy: LabelPolicy::for_labels(&labels).into(),
            labels: labels.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "AlertCounts")]
pub struct AlertCountsDto {
    pub low: u32,
    pub medium: u32,
    pub high: u32,
    pub critical: u32,
}

impl From<AlertCounts> for AlertCountsDto {
    fn from(counts: AlertCounts) -> Self {
        Self {
            low: counts.low,
            medium: counts.medium,
            high: counts.high,
            critical: counts.critical,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoHealth")]
pub struct RepoHealthDto {
    pub repo_id: String,
    pub dependabot: AvailabilityDto<AlertCountsDto>,
    pub secrets: AvailabilityDto<u32>,
    pub open_pull_requests: AvailabilityDto<u32>,
    pub default_branch_ci: AvailabilityDto<CiStatusDto>,
    pub updated: RepoFreshnessDto,
}

/// Antigüedad de cada dato: cuándo se confirmó por última vez, o `null` si nunca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoFreshness")]
pub struct RepoFreshnessDto {
    #[ts(type = "number | null")]
    pub repo: Option<i64>,
    #[ts(type = "number | null")]
    pub dependabot: Option<i64>,
    #[ts(type = "number | null")]
    pub secrets: Option<i64>,
    #[ts(type = "number | null")]
    pub pull_requests: Option<i64>,
    #[ts(type = "number | null")]
    pub runs: Option<i64>,
    #[ts(type = "number | null")]
    pub deployments: Option<i64>,
}

impl From<RepoFreshness> for RepoFreshnessDto {
    fn from(updated: RepoFreshness) -> Self {
        let secs = |at: Option<Timestamp>| at.map(|at| at.0);
        Self {
            repo: secs(updated.repo),
            dependabot: secs(updated.dependabot),
            secrets: secs(updated.secrets),
            pull_requests: secs(updated.pull_requests),
            runs: secs(updated.runs),
            deployments: secs(updated.deployments),
        }
    }
}

impl From<RepoHealth> for RepoHealthDto {
    fn from(health: RepoHealth) -> Self {
        Self {
            repo_id: health.repo_id.0.to_string(),
            dependabot: health.dependabot.into(),
            secrets: health.secrets.into(),
            open_pull_requests: health.open_pull_requests.into(),
            default_branch_ci: health.default_branch_ci.into(),
            updated: health.updated.into(),
        }
    }
}
