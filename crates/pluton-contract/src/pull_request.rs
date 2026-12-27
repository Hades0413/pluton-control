use pluton_domain::pull_request::PullRequest;
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullRequest")]
pub struct PullRequestDto {
    pub id: String,
    pub repo_id: String,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub draft: bool,
    pub branch: String,
    pub sha: String,
    pub url: String,
    pub green: bool,
}

impl PullRequestDto {
    /// `green` es el resultado de [`PullRequest::is_green`].
    #[must_use]
    pub fn new(pull_request: PullRequest, green: bool) -> Self {
        Self {
            id: pull_request.id.0.to_string(),
            repo_id: pull_request.repo_id.0.to_string(),
            number: pull_request.number,
            title: pull_request.title,
            author: pull_request.author,
            draft: pull_request.draft,
            branch: pull_request.branch,
            sha: pull_request.sha,
            url: pull_request.url.into_string(),
            green,
        }
    }
}
