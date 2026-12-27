//! Lo que se lee de GitHub: solo los campos que se usan. Los campos nuevos se ignoran y los valores de enumeración
//! llegan como texto para que uno desconocido no rompa la respuesta.

use serde::Deserialize;

use super::transport::Payload;

#[derive(Deserialize)]
pub(super) struct User {
    pub(super) id: u64,
    pub(super) login: String,
    #[serde(rename = "type", default)]
    pub(super) kind: String,
}

impl Payload for User {}

#[derive(Deserialize)]
pub(super) struct Login {
    pub(super) login: String,
}

impl Payload for Login {}

#[derive(Deserialize)]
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
    pub(super) pushed_at: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct DependabotAlert {
    pub(super) number: u32,
    pub(super) state: Option<String>,
    pub(super) security_advisory: Option<Advisory>,
    pub(super) security_vulnerability: Option<Vulnerability>,
    pub(super) html_url: String,
    pub(super) created_at: String,
}

#[derive(Deserialize)]
pub(super) struct Advisory {
    pub(super) summary: Option<String>,
    pub(super) severity: Option<String>,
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
