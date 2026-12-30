//! La ficha de un repositorio: unas pocas lecturas a la vez, solo al abrirla. Solo falla si falla la primera; lo demás,
//! si no llega, queda vacío y se dice.

use std::collections::HashMap;

use pluton_application::ports::FetchError;
use pluton_domain::link::GitHubUrl;
use pluton_domain::profile::{
    CONTRIBUTORS, Contributor, LatestVersion, RECENT_COMMITS, RepoProfile, languages,
};
use pluton_domain::repo::Repo;
use pluton_domain::sync::SyncError;
use secrecy::SecretString;
use serde::Deserialize;

use super::GitHubClient;
use super::dto::Retained;
use super::insight::{ListedCommit, MAX_AGE, commit, first_line};
use super::sources::optional_timestamp;
use super::transport::{Payload, Target};

#[derive(Deserialize)]
struct Summary {
    description: Option<String>,
    #[serde(default)]
    topics: Vec<String>,
    license: Option<License>,
    #[serde(default, rename = "stargazers_count")]
    stars: u32,
    #[serde(default, rename = "forks_count")]
    forks: u32,
    /// `watchers_count` son las estrellas: quienes siguen el repositorio son estos.
    #[serde(default, rename = "subscribers_count")]
    watchers: u32,
    #[serde(default)]
    size: u64,
    created_at: Option<String>,
    pushed_at: Option<String>,
}

#[derive(Deserialize)]
struct License {
    spdx_id: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(from = "HashMap<String, u64>")]
struct Languages(Vec<(String, u64)>);

impl From<HashMap<String, u64>> for Languages {
    fn from(found: HashMap<String, u64>) -> Self {
        Self(found.into_iter().collect())
    }
}

impl Retained for Languages {
    fn heap(&self) -> usize {
        self.0.capacity() * size_of::<(String, u64)>()
            + self
                .0
                .iter()
                .map(|(name, _)| name.capacity())
                .sum::<usize>()
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    html_url: String,
}

#[derive(Deserialize)]
struct Person {
    login: Option<String>,
    #[serde(default)]
    contributions: u32,
}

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

retained! {
    Summary { description, topics, license, stars, forks, watchers, size, created_at, pushed_at }
    License { spdx_id, name }
    Release { tag_name, name, published_at, html_url }
    Person { login, contributions }
}

impl Payload for Summary {}
impl Payload for Languages {}
impl Payload for Release {}

/// Lo que no se ha podido leer queda vacío. `absent` es la respuesta que significa «no hay», no un fallo.
fn part<T>(result: Result<T, FetchError>, absent: &[FetchError], partial: &mut bool) -> Option<T> {
    match result {
        Ok(found) => Some(found),
        Err(error) => {
            *partial |= !absent.contains(&error);
            None
        }
    }
}

impl GitHubClient {
    pub(super) async fn profile(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<RepoProfile, FetchError> {
        let session = self.transport.session(token)?;
        let five = RECENT_COMMITS.to_string();
        let people = CONTRIBUTORS.to_string();
        let summary = self.repo_url(repo, &[], &[])?;
        let by_language = self.repo_url(repo, &["languages"], &[])?;
        let release = self.repo_url(repo, &["releases", "latest"], &[])?;
        let commits = self.repo_url(repo, &["commits"], &[("per_page", &five)])?;
        let contributors = self.repo_url(repo, &["contributors"], &[("per_page", &people)])?;
        let (summary, by_language, release, commits, contributors) = tokio::join!(
            session.fetch_single::<Summary>(summary, Target::Lookup, MAX_AGE, |_| false),
            session.fetch_single::<Languages>(by_language, Target::Query, MAX_AGE, |_| false),
            session.fetch_single::<Release>(release, Target::Lookup, MAX_AGE, |_| false),
            session.fetch_single::<Vec<ListedCommit>>(commits, Target::Lookup, MAX_AGE, |_| false),
            session.fetch_single::<Vec<Person>>(contributors, Target::Query, MAX_AGE, |_| false),
        );
        let summary = summary?.data;
        let mut partial = false;
        let gone = [FetchError::Unavailable];
        let by_language = part(by_language, &[], &mut partial);
        // Sin publicaciones responde 404; un repositorio sin commits, 409.
        let release = part(release, &gone, &mut partial);
        let commits = part(commits, &gone, &mut partial);
        // Mientras GitHub los calcula responde 202, y 204 si no hay: ninguna de las dos es un fallo.
        let computing = [
            FetchError::Unavailable,
            FetchError::Failed(SyncError::InvalidResponse),
        ];
        let contributors = part(contributors, &computing, &mut partial);
        Ok(RepoProfile {
            description: first_line(summary.description.as_deref()),
            topics: summary
                .topics
                .iter()
                .filter_map(|topic| first_line(Some(topic)))
                .collect(),
            license: summary.license.as_ref().and_then(|license| {
                let id = license.spdx_id.as_deref().filter(|id| *id != "NOASSERTION");
                first_line(id.or(license.name.as_deref()))
            }),
            languages: by_language.map_or_else(Vec::new, |found| {
                let named = found
                    .data
                    .0
                    .iter()
                    .filter_map(|(name, size)| Some((first_line(Some(name))?, *size)))
                    .collect();
                languages(named)
            }),
            stars: summary.stars,
            forks: summary.forks,
            watchers: summary.watchers,
            size_kb: summary.size,
            created_at: optional_timestamp(summary.created_at.as_deref()),
            pushed_at: optional_timestamp(summary.pushed_at.as_deref()),
            latest_release: release.and_then(|found| {
                let raw = &found.data;
                let tag = first_line(Some(&raw.tag_name))?;
                Some(LatestVersion {
                    name: first_line(raw.name.as_deref()).unwrap_or_else(|| tag.clone()),
                    tag,
                    published_at: optional_timestamp(raw.published_at.as_deref()),
                    url: GitHubUrl::parse(&raw.html_url).ok()?.into_string(),
                })
            }),
            recent_commits: commits.map_or_else(Vec::new, |found| {
                let listed = found.data.iter().filter_map(commit);
                listed.take(RECENT_COMMITS).collect()
            }),
            contributors: contributors.map_or_else(Vec::new, |found| {
                found
                    .data
                    .iter()
                    .filter_map(|person| {
                        Some(Contributor {
                            login: first_line(person.login.as_deref())?,
                            commits: person.contributions,
                        })
                    })
                    .take(CONTRIBUTORS)
                    .collect()
            }),
            partial,
        })
    }
}
