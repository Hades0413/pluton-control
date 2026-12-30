//! Lo que se lee de GitHub: solo los campos que se usan. Los campos nuevos se ignoran y los valores de enumeración
//! llegan como texto para que uno desconocido no rompa la respuesta.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::transport::Payload;

/// Memoria que un valor retiene en el montón, para acotar la caché por lo que ocupa de verdad.
pub(super) trait Retained {
    fn heap(&self) -> usize;
}

impl Retained for String {
    fn heap(&self) -> usize {
        self.capacity()
    }
}

impl<T: Retained> Retained for Option<T> {
    fn heap(&self) -> usize {
        self.as_ref().map_or(0, Retained::heap)
    }
}

impl<T: Retained> Retained for Vec<T> {
    fn heap(&self) -> usize {
        self.capacity() * size_of::<T>() + self.iter().map(Retained::heap).sum::<usize>()
    }
}

/// Los campos se desestructuran sin `..`: uno nuevo que no se cuente no compila.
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

macro_rules! inline_only {
    ($($type:ty),+) => {
        $(impl Retained for $type {
            fn heap(&self) -> usize {
                0
            }
        })+
    };
}

inline_only!(bool, u32, u64, usize, f64, serde::de::IgnoredAny);

retained! {
    User { id, login, kind }
    Login { login }
    Installations { installations }
    Installation { id, account, repository_selection, suspended_at }
    InstallationRepos { repositories }
    Repo { id, name, owner, private, visibility, default_branch, archived, fork, pushed_at }
    Tree { tree, truncated }
    TreeEntry { path, kind, sha }
    Branch { protected }
    BranchRule { kind }
    DependabotAlert { number, state, security_advisory, security_vulnerability, dependency, html_url, created_at }
    AlertedDependency { package }
    AlertedPackage { name }
    Advisory { summary, severity }
    Vulnerability { severity }
    SecretAlert {
        number, state, secret_type, secret_type_display_name, html_url, created_at, first_location_detected
    }
    FirstLocation { path, start_line }
    PullRequest { id, number, title, user, draft, head, html_url, created_at }
    Head { branch, sha }
    Runs { workflow_runs }
    Run {
        id, name, display_title, path, head_branch, head_sha, event, actor, status, conclusion, started_at, created_at,
        updated_at, html_url
    }
    Jobs { total_count, jobs }
    Job {
        id, run_id, name, status, conclusion, started_at, completed_at, runner_name, runner_group_name, labels,
        steps
    }
    Step { number, name, status, conclusion, started_at, completed_at }
    Deployment { id, environment, production_environment, transient_environment, reference, creator, created_at }
    DeploymentStatus { state }
}

#[derive(Deserialize)]
pub(super) struct User {
    pub(super) id: u64,
    pub(super) login: String,
    #[serde(rename = "type", default)]
    pub(super) kind: String,
}

impl Payload for User {}

#[derive(Deserialize, Clone)]
pub(super) struct Login {
    pub(super) login: String,
}

impl Payload for Login {}

#[derive(Deserialize, Clone)]
pub(super) struct Repo {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) owner: Login,
    #[serde(default)]
    pub(super) private: bool,
    pub(super) visibility: Option<String>,
    pub(super) default_branch: Option<String>,
    #[serde(default)]
    pub(super) archived: bool,
    #[serde(default)]
    pub(super) fork: bool,
    pub(super) pushed_at: Option<String>,
}

/// Dónde está instalada la GitHub App del usuario.
#[derive(Deserialize)]
pub(super) struct Installations {
    pub(super) installations: Vec<Installation>,
}

impl Payload for Installations {
    fn items(&self) -> usize {
        self.installations.len()
    }
}

#[derive(Deserialize)]
pub(super) struct Installation {
    pub(super) id: u64,
    pub(super) account: Option<User>,
    pub(super) repository_selection: Option<String>,
    pub(super) suspended_at: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct InstallationRepos {
    pub(super) repositories: Vec<Repo>,
}

impl Payload for InstallationRepos {
    fn items(&self) -> usize {
        self.repositories.len()
    }
}

#[derive(Deserialize)]
pub(super) struct DependabotAlert {
    pub(super) number: u32,
    pub(super) state: Option<String>,
    pub(super) security_advisory: Option<Advisory>,
    pub(super) security_vulnerability: Option<Vulnerability>,
    pub(super) dependency: Option<AlertedDependency>,
    pub(super) html_url: String,
    pub(super) created_at: String,
}

#[derive(Deserialize)]
pub(super) struct Advisory {
    pub(super) summary: Option<String>,
    pub(super) severity: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct AlertedDependency {
    pub(super) package: Option<AlertedPackage>,
}

#[derive(Deserialize)]
pub(super) struct AlertedPackage {
    pub(super) name: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Vulnerability {
    pub(super) severity: Option<String>,
}

/// No tiene el campo `secret`: aunque GitHub lo enviara, se descarta al leer.
#[derive(Deserialize)]
pub(super) struct SecretAlert {
    pub(super) number: u32,
    pub(super) state: Option<String>,
    pub(super) secret_type: Option<String>,
    pub(super) secret_type_display_name: Option<String>,
    pub(super) html_url: String,
    pub(super) created_at: String,
    #[serde(default, deserialize_with = "first_location")]
    pub(super) first_location_detected: FirstLocation,
}

/// Lo que se usa de la primera ubicación de un secreto.
#[derive(Default)]
pub(super) struct FirstLocation {
    pub(super) path: Option<String>,
    pub(super) start_line: Option<u32>,
}

/// GitHub no documenta sus campos: lo que no tenga la forma esperada se queda en `None`, sin romper la lista.
fn first_location<'de, D: Deserializer<'de>>(source: D) -> Result<FirstLocation, D::Error> {
    let value = Value::deserialize(source)?;
    Ok(FirstLocation {
        path: value["path"].as_str().map(str::to_owned),
        start_line: value["start_line"]
            .as_u64()
            .and_then(|line| u32::try_from(line).ok()),
    })
}

#[derive(Deserialize)]
pub(super) struct PullRequest {
    pub(super) id: u64,
    pub(super) number: u32,
    pub(super) title: String,
    pub(super) user: Option<Login>,
    #[serde(default)]
    pub(super) draft: bool,
    pub(super) head: Head,
    pub(super) html_url: String,
    pub(super) created_at: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Head {
    #[serde(rename = "ref")]
    pub(super) branch: String,
    pub(super) sha: String,
}

#[derive(Deserialize)]
pub(super) struct Runs {
    pub(super) workflow_runs: Vec<Run>,
}

impl Payload for Runs {
    fn items(&self) -> usize {
        self.workflow_runs.len()
    }
}

#[derive(Deserialize)]
pub(super) struct Run {
    pub(super) id: u64,
    pub(super) name: Option<String>,
    pub(super) display_title: Option<String>,
    pub(super) path: Option<String>,
    pub(super) head_branch: Option<String>,
    pub(super) head_sha: String,
    pub(super) event: String,
    pub(super) actor: Option<Login>,
    pub(super) status: Option<String>,
    pub(super) conclusion: Option<String>,
    #[serde(rename = "run_started_at")]
    pub(super) started_at: Option<String>,
    pub(super) created_at: Option<String>,
    pub(super) updated_at: Option<String>,
    pub(super) html_url: String,
}

#[derive(Deserialize)]
pub(super) struct Jobs {
    #[serde(default)]
    pub(super) total_count: usize,
    pub(super) jobs: Vec<Job>,
}

impl Payload for Jobs {
    fn items(&self) -> usize {
        self.jobs.len()
    }
}

#[derive(Deserialize)]
pub(super) struct Job {
    pub(super) id: u64,
    pub(super) run_id: u64,
    pub(super) name: String,
    pub(super) status: Option<String>,
    pub(super) conclusion: Option<String>,
    pub(super) started_at: Option<String>,
    pub(super) completed_at: Option<String>,
    pub(super) runner_name: Option<String>,
    pub(super) runner_group_name: Option<String>,
    #[serde(default)]
    pub(super) labels: Vec<String>,
    #[serde(default)]
    pub(super) steps: Vec<Step>,
}

#[derive(Deserialize)]
pub(super) struct Step {
    pub(super) number: u32,
    pub(super) name: String,
    pub(super) status: Option<String>,
    pub(super) conclusion: Option<String>,
    pub(super) started_at: Option<String>,
    pub(super) completed_at: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Deployment {
    pub(super) id: u64,
    pub(super) environment: String,
    pub(super) production_environment: Option<bool>,
    pub(super) transient_environment: Option<bool>,
    #[serde(rename = "ref")]
    pub(super) reference: String,
    pub(super) creator: Option<Login>,
    pub(super) created_at: String,
}

#[derive(Deserialize)]
pub(super) struct DeploymentStatus {
    pub(super) state: String,
}

/// Un árbol de Git: los nombres de los archivos y la huella de cada uno.
#[derive(Deserialize)]
pub(super) struct Tree {
    pub(super) tree: Vec<TreeEntry>,
    /// No están todos.
    #[serde(default)]
    pub(super) truncated: bool,
}

impl Payload for Tree {}

#[derive(Deserialize, Clone)]
pub(super) struct TreeEntry {
    pub(super) path: String,
    /// `blob`, `tree` o `commit`.
    #[serde(rename = "type")]
    pub(super) kind: String,
    pub(super) sha: String,
}

#[derive(Deserialize)]
pub(super) struct Branch {
    #[serde(default)]
    pub(super) protected: bool,
}

impl Payload for Branch {}

/// Una regla de un ruleset que se aplica a una rama.
#[derive(Deserialize)]
pub(super) struct BranchRule {
    #[serde(rename = "type")]
    pub(super) kind: String,
}
