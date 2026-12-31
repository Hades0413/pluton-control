//! Lo que se escribe en GitHub: cada [`RemoteAction`] tiene aquí su ruta y su cuerpo, y no hay otra forma de llegar a
//! [`Session::change`]. Nunca se repite un envío.

use pluton_application::ports::{FetchError, RemoteWriter, WriteError};
use pluton_domain::detail::{MergeState, Mergeable};
use pluton_domain::remote::{
    MergeMethod, PullNow, RemoteAction, RemotePowers, TokenWrites, Verdict,
};
use pluton_domain::repo::{Repo, Visibility};
use secrecy::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};

use super::GitHubClient;
use super::details::{PAGE, Pull, pull_state};
use super::transport::{Refused, Session, Verb};

/// Los permisos de un token clásico, por su nombre en GitHub.
const FULL: &str = "repo";
const PUBLIC: &str = "public_repo";

#[derive(Deserialize)]
struct Permissions {
    #[serde(default)]
    push: bool,
}

#[derive(Deserialize)]
struct RepoPowers {
    permissions: Option<Permissions>,
    /// Solo vienen si se puede escribir en él.
    #[serde(default)]
    allow_merge_commit: bool,
    #[serde(default)]
    allow_squash_merge: bool,
    #[serde(default)]
    allow_rebase_merge: bool,
}

#[derive(Deserialize)]
struct BranchHead {
    object: Pointed,
}

#[derive(Deserialize)]
struct Pointed {
    sha: String,
}

#[derive(Deserialize)]
struct Created {
    number: u32,
}

/// Un envío: verbo, ruta dentro del repositorio y cuerpo.
fn request(action: &RemoteAction) -> (Verb, Vec<String>, Value) {
    let path = |parts: &[&str]| parts.iter().map(|&part| part.to_owned()).collect();
    match action {
        RemoteAction::Merge {
            number,
            method,
            head,
            // GitHub no lo admite en el envío: se ha mirado justo antes.
            base: _,
        } => {
            let method = match method {
                MergeMethod::Merge => "merge",
                MergeMethod::Squash => "squash",
                MergeMethod::Rebase => "rebase",
            };
            (
                Verb::Put,
                path(&["pulls", &number.to_string(), "merge"]),
                // Con `sha`, GitHub también se niega si la rama ha cambiado.
                json!({ "sha": head, "merge_method": method }),
            )
        }
        RemoteAction::Review {
            number,
            verdict,
            body,
            head,
        } => {
            let event = match verdict {
                Verdict::Approve => "APPROVE",
                Verdict::RequestChanges => "REQUEST_CHANGES",
            };
            (
                Verb::Post,
                path(&["pulls", &number.to_string(), "reviews"]),
                json!({ "event": event, "body": body, "commit_id": head }),
            )
        }
        RemoteAction::Comment { number, body } => (
            Verb::Post,
            path(&["issues", &number.to_string(), "comments"]),
            json!({ "body": body }),
        ),
        RemoteAction::Close { number } => (
            Verb::Patch,
            path(&["pulls", &number.to_string()]),
            json!({ "state": "closed" }),
        ),
        RemoteAction::Reopen { number } => (
            Verb::Patch,
            path(&["pulls", &number.to_string()]),
            json!({ "state": "open" }),
        ),
        RemoteAction::Create {
            title,
            body,
            head,
            base,
            // Se ha comprobado justo antes: GitHub no lo admite en el envío.
            commit: _,
            draft,
        } => (
            Verb::Post,
            path(&["pulls"]),
            json!({ "title": title, "body": body, "head": head, "base": base, "draft": draft }),
        ),
        RemoteAction::Rerun { run, only_failed } => {
            let what = if *only_failed {
                "rerun-failed-jobs"
            } else {
                "rerun"
            };
            (
                Verb::Post,
                path(&["actions", "runs", &run.0.to_string(), what]),
                json!({}),
            )
        }
        RemoteAction::Cancel { run } => (
            Verb::Post,
            path(&["actions", "runs", &run.0.to_string(), "cancel"]),
            json!({}),
        ),
    }
}

/// Qué quiere decir un rechazo de GitHub. Su texto solo se mira: nunca sale de aquí.
fn refusal(action: &RemoteAction, refused: &Refused) -> WriteError {
    let about_run = matches!(
        action,
        RemoteAction::Rerun { .. } | RemoteAction::Cancel { .. }
    );
    let says = |text: &str| refused.message.contains(text);
    match refused.status {
        // Las ejecuciones antiguas o en marcha contestan 403 con su motivo.
        403 | 409 if about_run && (refused.status == 409 || says("run") && !says("resource")) => {
            WriteError::RunState
        }
        // GitHub contesta 404 a quien no puede escribir.
        403 | 404 | 410 | 451 => WriteError::Fetch(FetchError::NoPermission),
        405 => WriteError::NotMergeable,
        409 => WriteError::HeadMoved,
        422 if says("your own pull request") => WriteError::OwnPull,
        422 if says("already exists") => WriteError::AlreadyExists,
        422 if says("no commits between") => WriteError::NothingToMerge,
        _ => WriteError::Rejected,
    }
}

impl GitHubClient {
    fn forget_pull(
        &self,
        session: &Session<'_>,
        repo: &Repo,
        number: u32,
    ) -> Result<(), FetchError> {
        let number = number.to_string();
        session.expire(&self.repo_url(repo, &["pulls", &number], &[])?);
        session.expire(&self.repo_url(repo, &["pulls", &number, "files"], &[PAGE])?);
        Ok(())
    }
}

impl RemoteWriter for GitHubClient {
    async fn powers(&self, repo: &Repo, token: &SecretString) -> Result<RemotePowers, FetchError> {
        let url = self.repo_url(repo, &[], &[])?;
        let session = self.transport.session(token)?;
        let (found, scopes) = session.fetch_now::<RepoPowers>(url).await?;
        let push = found.permissions.is_some_and(|given| given.push);
        let token = match scopes {
            Some(scopes) => {
                let has = |wanted: &str| scopes.iter().any(|scope| scope == wanted);
                if has(FULL) || (has(PUBLIC) && repo.visibility == Visibility::Public) {
                    TokenWrites::Yes
                } else {
                    TokenWrites::No
                }
            }
            None => TokenWrites::Unknown,
        };
        let methods = [
            (found.allow_squash_merge, MergeMethod::Squash),
            (found.allow_merge_commit, MergeMethod::Merge),
            (found.allow_rebase_merge, MergeMethod::Rebase),
        ];
        Ok(RemotePowers {
            label_locked: false,
            token,
            push,
            methods: methods
                .into_iter()
                .filter_map(|(allowed, method)| allowed.then_some(method))
                .collect(),
        })
    }

    async fn pull_now(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> Result<PullNow, FetchError> {
        let url = self.repo_url(repo, &["pulls", &number.to_string()], &[])?;
        let session = self.transport.session(token)?;
        let (pull, _) = session.fetch_now::<Pull>(url).await?;
        // Si no es lo que se veía, lo siguiente que se enseñe tiene que ser lo de ahora.
        self.forget_pull(&session, repo, number)?;
        Ok(PullNow {
            head: pull.head.sha.clone(),
            base: pull.base.branch.clone(),
            state: pull_state(&pull),
            draft: pull.draft,
            mergeable: Mergeable::from_github(pull.mergeable),
            merge_state: MergeState::from_github(pull.mergeable_state.as_deref()),
        })
    }

    async fn branch_now(
        &self,
        repo: &Repo,
        branch: &str,
        token: &SecretString,
    ) -> Result<String, FetchError> {
        let segments: Vec<&str> = ["git", "ref", "heads"]
            .into_iter()
            .chain(branch.split('/'))
            .collect();
        let url = self.repo_url(repo, &segments, &[])?;
        let session = self.transport.session(token)?;
        let (found, _) = session.fetch_now::<BranchHead>(url).await?;
        Ok(found.object.sha)
    }

    async fn act(
        &self,
        repo: &Repo,
        action: &RemoteAction,
        token: &SecretString,
    ) -> Result<Option<u32>, WriteError> {
        let (verb, path, body) = request(action);
        let segments: Vec<&str> = path.iter().map(String::as_str).collect();
        let url = self.repo_url(repo, &segments, &[])?;
        let session = self.transport.session(token)?;
        let answer = session.change(verb, url, &body).await;
        // El detalle guardado ya no vale: ni si ha salido bien, ni si ha salido mal, ni si no se sabe.
        if let Some(number) = action.pull() {
            self.forget_pull(&session, repo, number)?;
        }
        let bytes = answer?.map_err(|refused| refusal(action, &refused))?;
        if !matches!(action, RemoteAction::Create { .. }) {
            return Ok(None);
        }
        // Creado está: sin poder leer su número, se busca en la lista.
        Ok(serde_json::from_slice::<Created>(&bytes)
            .ok()
            .map(|created| created.number))
    }
}
