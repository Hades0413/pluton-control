//! [`AuditSource`]: el árbol de archivos de la rama principal, los flujos y `dependabot.yml` (solo los que cambian) y la
//! protección de la rama. Todo con `GET` y con permisos de lectura que la aplicación ya pide: *Contents* y *Metadata*.

use std::path::Path;
use std::sync::Arc;

use pluton_application::ports::{AuditReading, AuditSource, FetchError};
use pluton_domain::audit::{
    AuditFacts, Contents, DependabotFile, Protection, RepoFiles, WorkflowFacts,
};
use pluton_domain::repo::Repo;
use secrecy::SecretString;

use super::sources::{is_name, is_owner};
use super::transport::{RAW, Session, Target, invalid};
use super::{GitHubClient, dto, workflow};

/// Flujos que se leen por repositorio; con más, sus reglas quedan sin poder saberse.
const MAX_WORKFLOWS: usize = 30;
const MAX_FILE: usize = 256 * 1024;
const DEPENDABOT: [&str; 2] = [".github/dependabot.yml", ".github/dependabot.yaml"];
/// Reglas de un ruleset que de verdad protegen una rama.
const PROTECTING: [&str; 6] = [
    "deletion",
    "non_fast_forward",
    "pull_request",
    "required_status_checks",
    "required_signatures",
    "update",
];

fn is_workflow(path: &str) -> bool {
    path.strip_prefix(".github/workflows/").is_some_and(|name| {
        let yaml = Path::new(name).extension();
        !name.contains('/') && yaml.is_some_and(|end| end == "yml" || end == "yaml")
    })
}

/// Los archivos que hay y, con el árbol recortado, lo que se ha podido ver.
struct Listing {
    entries: Vec<dto::TreeEntry>,
    partial: bool,
}

impl GitHubClient {
    async fn tree(
        &self,
        session: &Session<'_>,
        repo: &Repo,
        reference: &str,
        recursive: bool,
    ) -> Result<Arc<dto::Tree>, FetchError> {
        let query: &[(&str, &str)] = if recursive {
            &[("recursive", "1")]
        } else {
            &[]
        };
        let url = self.transport.url(
            &["repos", &repo.owner, &repo.name, "git", "trees", reference],
            query,
        )?;
        Ok(session.fetch::<dto::Tree>(url, Target::Query).await?.data)
    }

    /// Si la lista entera no cabe en una respuesta, se miran la raíz y `.github`: lo demás queda sin saberse.
    async fn listing(&self, session: &Session<'_>, repo: &Repo) -> Result<Listing, FetchError> {
        let all = self.tree(session, repo, &repo.default_branch, true).await?;
        if !all.truncated {
            return Ok(Listing {
                entries: all.tree.clone(),
                partial: false,
            });
        }
        let root = self
            .tree(session, repo, &repo.default_branch, false)
            .await?;
        let mut entries = root.tree.clone();
        if let Some(folder) = root
            .tree
            .iter()
            .find(|entry| entry.path == ".github" && entry.kind == "tree")
        {
            let inside = self.tree(session, repo, &folder.sha, true).await?;
            entries.extend(inside.tree.iter().map(|entry| dto::TreeEntry {
                path: format!(".github/{}", entry.path),
                kind: entry.kind.clone(),
                sha: entry.sha.clone(),
            }));
        }
        Ok(Listing {
            entries,
            partial: true,
        })
    }

    /// El contenido de un archivo por su huella; `None` si es demasiado grande. No queda en ninguna caché.
    async fn blob(
        &self,
        session: &Session<'_>,
        repo: &Repo,
        sha: &str,
    ) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>, FetchError> {
        let url = self.transport.url(
            &["repos", &repo.owner, &repo.name, "git", "blobs", sha],
            &[],
        )?;
        session.fetch_private(url, RAW, MAX_FILE).await
    }

    async fn contents(
        &self,
        session: &Session<'_>,
        repo: &Repo,
        known: Option<&AuditFacts>,
    ) -> Result<Contents, FetchError> {
        let listing = self.listing(session, repo).await?;
        let (old_workflows, old_dependabot) = match known.map(|facts| &facts.contents) {
            Some(Contents::Read {
                workflows,
                dependabot,
                ..
            }) => (workflows.as_slice(), dependabot.as_ref()),
            _ => (&[][..], None),
        };
        let mut files = RepoFiles {
            partial: listing.partial,
            ..RepoFiles::default()
        };
        let mut workflows: Vec<WorkflowFacts> = Vec::new();
        let mut dependabot = None;
        let mut left_out = false;
        for entry in listing.entries.iter().filter(|entry| entry.kind == "blob") {
            files.add(&entry.path);
            if is_workflow(&entry.path) {
                if workflows.len() >= MAX_WORKFLOWS {
                    left_out = true;
                    continue;
                }
                let found = old_workflows
                    .iter()
                    .find(|old| old.path == entry.path && old.sha == entry.sha);
                workflows.push(if let Some(old) = found {
                    old.clone()
                } else {
                    let bytes = self.blob(session, repo, &entry.sha).await?;
                    let bytes = bytes.as_deref().map(Vec::as_slice);
                    workflow::workflow(&entry.path, &entry.sha, bytes)
                });
            } else if DEPENDABOT.contains(&entry.path.as_str()) {
                let found = old_dependabot.filter(|old| old.sha == entry.sha);
                dependabot = Some(if let Some(old) = found {
                    old.clone()
                } else {
                    let bytes = self.blob(session, repo, &entry.sha).await?;
                    let found = bytes.and_then(|bytes| workflow::dependabot(bytes.as_slice()));
                    DependabotFile {
                        sha: entry.sha.clone(),
                        readable: found.is_some(),
                        ecosystems: found.unwrap_or_default(),
                    }
                });
            }
        }
        if left_out {
            workflows.push(WorkflowFacts::default());
        }
        Ok(Contents::Read {
            files,
            workflows,
            dependabot,
        })
    }

    /// La protección clásica se ve en la rama (`protected`); los rulesets, en sus reglas. Ninguna de las dos consultas
    /// pide permisos de administración.
    async fn protection(
        &self,
        session: &Session<'_>,
        repo: &Repo,
    ) -> Result<Protection, FetchError> {
        let segments = ["repos", &repo.owner, &repo.name];
        let url = self.transport.url(
            &[&segments[..], &["branches", &repo.default_branch]].concat(),
            &[],
        )?;
        // Sin permiso para ver la rama, que no haya reglas no dice que esté sin proteger: puede tener la clásica.
        let hidden = match session.fetch::<dto::Branch>(url, Target::Lookup).await {
            Ok(page) if page.data.protected => return Ok(Protection::Protected),
            Ok(_) | Err(FetchError::Unavailable) => false,
            Err(FetchError::NoPermission) => true,
            Err(error) => return Err(error),
        };
        let url = self.transport.url(
            &[&segments[..], &["rules", "branches", &repo.default_branch]].concat(),
            &[("per_page", "100")],
        )?;
        match session
            .fetch::<Vec<dto::BranchRule>>(url, Target::Query)
            .await
        {
            Ok(page) => Ok(
                if page
                    .data
                    .iter()
                    .any(|rule| PROTECTING.contains(&rule.kind.as_str()))
                {
                    Protection::Protected
                } else if hidden {
                    Protection::NoPermission
                } else {
                    Protection::Unprotected
                },
            ),
            Err(FetchError::Unavailable) => Ok(Protection::NotOffered),
            Err(FetchError::NoPermission) => Ok(Protection::NoPermission),
            Err(error) => Err(error),
        }
    }
}

impl AuditSource for GitHubClient {
    async fn audit(
        &self,
        repo: &Repo,
        known: Option<&AuditFacts>,
        token: &SecretString,
    ) -> Result<AuditReading, FetchError> {
        if !is_owner(&repo.owner) || !is_name(&repo.name, 100) || repo.default_branch.is_empty() {
            return Err(invalid());
        }
        let session = self.transport.session(token)?;
        let contents = match self.contents(&session, repo, known).await {
            Ok(contents) => contents,
            // Sin commits no hay árbol ni rama.
            Err(FetchError::Unavailable) => {
                return Ok(AuditReading {
                    contents: Contents::Empty,
                    protection: Protection::Unprotected,
                });
            }
            Err(FetchError::NoPermission) => Contents::NoPermission,
            Err(error) => return Err(error),
        };
        let protection = self.protection(&session, repo).await?;
        Ok(AuditReading {
            contents,
            protection,
        })
    }
}
