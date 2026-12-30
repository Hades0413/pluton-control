//! Repositorios y su estado de salud.

use crate::access::Availability;
use crate::id::{AccountId, RepoId};
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    pub id: RepoId,
    pub account_id: AccountId,
    pub owner: String,
    pub name: String,
    pub visibility: Visibility,
    pub default_branch: String,
    pub archived: bool,
    /// Copia de otro repositorio: el estándar no se le aplica.
    pub fork: bool,
    pub last_activity: Option<Timestamp>,
}

/// Alertas de Dependabot abiertas por gravedad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AlertCounts {
    pub low: u32,
    pub medium: u32,
    pub high: u32,
    pub critical: u32,
}

/// CI de la rama principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CiStatus {
    Passing,
    Broken,
    /// Sin ninguna ejecución con resultado.
    NoRuns,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoHealth {
    pub repo_id: RepoId,
    pub dependabot: Availability<AlertCounts>,
    pub secrets: Availability<u32>,
    pub open_pull_requests: Availability<u32>,
    pub default_branch_ci: Availability<CiStatus>,
    pub updated: RepoFreshness,
}

/// Cuándo se confirmó por última vez cada dato de un repositorio. `None`: nunca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RepoFreshness {
    /// La lista de repositorios de la cuenta.
    pub repo: Option<Timestamp>,
    pub dependabot: Option<Timestamp>,
    pub secrets: Option<Timestamp>,
    pub pull_requests: Option<Timestamp>,
    pub runs: Option<Timestamp>,
    pub deployments: Option<Timestamp>,
}
