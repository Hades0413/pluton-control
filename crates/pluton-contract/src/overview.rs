//! El detalle de un commit, la ficha de un repositorio y la lista de PR abiertos. Los textos son de terceros, llegan
//! tapados y van como texto plano.

use pluton_domain::commit::CommitDetail;
use pluton_domain::graph::Commit;
use pluton_domain::mask;
use pluton_domain::profile::RepoProfile;
use pluton_domain::pull_request::{CommitCi, PullRequest};
use pluton_domain::repo::Repo;
use pluton_domain::text::plain;
use serde::Serialize;
use ts_rs::TS;

use crate::detail::{ChangedFileDto, CommitCiDto};
use crate::inbox::RepoRefDto;
use crate::report::DataStatusDto;

/// Largo máximo de un título.
const MAX_TITLE: usize = 500;

fn web(repo: &Repo, tail: &str) -> String {
    format!("https://github.com/{}/{}/{tail}", repo.owner, repo.name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CommitDetail")]
pub struct CommitDetailDto {
    pub repo: RepoRefDto,
    pub sha: String,
    pub title: String,
    pub body: String,
    pub body_truncated: bool,
    pub author: Option<String>,
    #[ts(type = "number | null")]
    pub committed_at: Option<i64>,
    pub additions: u32,
    pub deletions: u32,
    pub files: Vec<ChangedFileDto>,
    pub more_files: bool,
    pub verified: Option<bool>,
    pub parents: Vec<String>,
    pub url: String,
}

impl CommitDetailDto {
    #[must_use]
    pub fn new(repo: &Repo, detail: CommitDetail) -> Self {
        Self {
            repo: repo.into(),
            url: web(repo, &format!("commit/{}", detail.sha)),
            sha: detail.sha,
            title: detail.title,
            body: detail.body,
            body_truncated: detail.body_truncated,
            author: detail.author,
            committed_at: detail.committed_at.map(|at| at.0),
            additions: detail.additions,
            deletions: detail.deletions,
            files: detail.files.into_iter().map(Into::into).collect(),
            more_files: detail.more_files,
            verified: detail.verified,
            parents: detail.parents,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullItem")]
pub struct PullItemDto {
    pub repo: RepoRefDto,
    pub number: u32,
    pub title: String,
    pub author: String,
    /// Lo abrió un programa (Dependabot, Renovate…).
    pub bot: bool,
    pub draft: bool,
    pub branch: String,
    pub ci: CommitCiDto,
    pub url: String,
    #[ts(type = "number | null")]
    pub created_at: Option<i64>,
}

impl PullItemDto {
    #[must_use]
    pub fn new(repo: &Repo, pull: PullRequest, ci: CommitCi) -> Self {
        let text = |text: &str| plain(&mask::free_text(text), MAX_TITLE).0;
        Self {
            repo: repo.into(),
            number: pull.number,
            title: text(&pull.title),
            bot: pull.author.ends_with("[bot]"),
            author: text(&pull.author),
            draft: pull.draft,
            branch: plain(&mask::path(&pull.branch), MAX_TITLE).0,
            ci: ci.into(),
            url: pull.url.into_string(),
            created_at: pull.created_at.map(|at| at.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "PullsReport")]
pub struct PullsReportDto {
    /// El más reciente primero; sin fecha, al final.
    pub items: Vec<PullItemDto>,
    pub data: DataStatusDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, rename = "RepoLanguage")]
pub struct RepoLanguageDto {
    /// Vacío: los demás juntos.
    pub name: String,
    pub percent: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoRelease")]
pub struct RepoReleaseDto {
    pub tag: String,
    pub name: String,
    #[ts(type = "number | null")]
    pub published_at: Option<i64>,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RepoCommit")]
pub struct RepoCommitDto {
    pub sha: String,
    pub title: String,
    pub author: Option<String>,
    #[ts(type = "number | null")]
    pub date: Option<i64>,
    pub url: String,
}

impl RepoCommitDto {
    fn new(repo: &Repo, commit: Commit) -> Self {
        Self {
            url: web(repo, &format!("commit/{}", commit.sha)),
            sha: commit.sha,
            title: commit.message,
            author: commit.author,
            date: commit.date.map(|at| at.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RepoContributor")]
pub struct RepoContributorDto {
    pub login: String,
    pub commits: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoOverview")]
pub struct RepoOverviewDto {
    pub repo: RepoRefDto,
    pub description: Option<String>,
    pub topics: Vec<String>,
    pub license: Option<String>,
    /// Los 6 mayores y, si hay más, el resto.
    pub languages: Vec<RepoLanguageDto>,
    pub stars: u32,
    pub forks: u32,
    pub watchers: u32,
    #[ts(type = "number")]
    pub size_kb: u64,
    #[ts(type = "number | null")]
    pub created_at: Option<i64>,
    #[ts(type = "number | null")]
    pub pushed_at: Option<i64>,
    pub latest_release: Option<RepoReleaseDto>,
    pub recent_commits: Vec<RepoCommitDto>,
    pub contributors: Vec<RepoContributorDto>,
    /// Alguna parte no se pudo leer.
    pub partial: bool,
}

impl RepoOverviewDto {
    #[must_use]
    pub fn new(repo: &Repo, profile: RepoProfile) -> Self {
        Self {
            repo: repo.into(),
            description: profile.description,
            topics: profile.topics,
            license: profile.license,
            languages: profile
                .languages
                .into_iter()
                .map(|language| RepoLanguageDto {
                    name: language.name,
                    percent: f64::from(language.tenths) / 10.0,
                })
                .collect(),
            stars: profile.stars,
            forks: profile.forks,
            watchers: profile.watchers,
            size_kb: profile.size_kb,
            created_at: profile.created_at.map(|at| at.0),
            pushed_at: profile.pushed_at.map(|at| at.0),
            latest_release: profile.latest_release.map(|release| RepoReleaseDto {
                tag: release.tag,
                name: release.name,
                published_at: release.published_at.map(|at| at.0),
                url: release.url,
            }),
            recent_commits: profile
                .recent_commits
                .into_iter()
                .map(|commit| RepoCommitDto::new(repo, commit))
                .collect(),
            contributors: profile
                .contributors
                .into_iter()
                .map(|each| RepoContributorDto {
                    login: each.login,
                    commits: each.commits,
                })
                .collect(),
            partial: profile.partial,
        }
    }
}
