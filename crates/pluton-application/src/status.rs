//! Cuánto se puede confiar en lo que hay en la caché: antigüedad, fuentes fallidas y datos sin consultar.

use std::collections::HashMap;

use pluton_domain::account::Account;
use pluton_domain::id::RepoId;
use pluton_domain::repo::Repo;
use pluton_domain::sync::{Resource, SyncState};
use pluton_domain::time::Timestamp;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository, RepoDataState, RepoDataStatus, RepoResource};
use crate::scope;

pub struct GetDataStatus<'a, D, C> {
    pub data: &'a D,
    pub config: &'a C,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataStatus {
    pub accounts: Vec<Account>,
    /// Las fuentes esperadas de los recursos pedidos, también las que nunca se han sincronizado.
    pub sources: Vec<SyncState>,
    /// Repositorios visibles con algún dato que nunca se ha consultado.
    pub pending_repos: usize,
    /// Cuántos repositorios visibles no tienen cada dato, y por qué.
    pub gaps: Vec<DataGap>,
    /// Cuentas conectadas que están ocultas y no entran en lo anterior: «todo bien» no las incluye.
    pub hidden_owners: usize,
}

/// Por qué falta un dato en un repositorio, en el orden en que se entregan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapReason {
    /// Nunca se ha consultado.
    NotSynced,
    NoPermission,
    /// Hoy no se produce: una función desactivada tiene respuesta y no cuenta como dato que falta.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataGap {
    pub resource: Resource,
    pub reason: GapReason,
    pub repos: usize,
}

impl DataStatus {
    /// Hay cuentas, el último intento de cada fuente salió bien y no falta ningún dato.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.pending_repos == 0
            && !self.sources.is_empty()
            && self.sources.iter().all(SyncState::last_attempt_succeeded)
    }

    /// El éxito más antiguo entre las fuentes; `None` si alguna no ha tenido ninguno.
    #[must_use]
    pub fn updated_at(&self) -> Option<Timestamp> {
        self.sources
            .iter()
            .map(|source| source.last_ok)
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .min()
    }
}

impl<D: DataRepository, C: ConfigRepository> GetDataStatus<'_, D, C> {
    /// Estado de los datos que salen de `resources`. No toca la red ni el llavero.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(
        &self,
        ctx: &Context,
        resources: &[Resource],
    ) -> Result<DataStatus, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let mut accounts = scope::accounts(self.data, ctx).await?;
        accounts.retain(|account| !rules.is_owner_excluded(&account.owner));
        let hidden = self.config.preferences(ctx).await?.hidden_owners;
        let connected = accounts.len();
        accounts.retain(|account| !hidden.contains(&account.owner));
        let hidden_owners = connected - accounts.len();
        let repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let states = self.data.sync_states(ctx).await?;
        let data = self.data.repo_data_states(ctx).await?;
        Ok(DataStatus {
            sources: expected_sources(&accounts, resources, &states),
            pending_repos: pending_repos(&repos, resources, &data),
            gaps: gaps(&repos, resources, &data),
            accounts,
            hidden_owners,
        })
    }
}

/// Una entrada por cuenta y recurso, haya o no registro.
pub(crate) fn expected_sources(
    accounts: &[Account],
    resources: &[Resource],
    states: &[SyncState],
) -> Vec<SyncState> {
    accounts
        .iter()
        .flat_map(|account| resources.iter().map(|&resource| (account.id, resource)))
        .map(|(account_id, resource)| {
            states
                .iter()
                .find(|state| state.account_id == account_id && state.resource == resource)
                .copied()
                .unwrap_or(SyncState {
                    account_id,
                    resource,
                    last_ok: None,
                    last_error: None,
                })
        })
        .collect()
}

/// Repositorios sin ningún registro de alguno de los datos pedidos. «Sin permiso» y «no disponible» tienen registro.
pub(crate) fn pending_repos(
    repos: &[Repo],
    resources: &[Resource],
    data: &[RepoDataStatus],
) -> usize {
    let known = states_by_repo(data);
    repos
        .iter()
        .filter(|repo| {
            requested(resources).any(|resource| !known.contains_key(&(repo.id, resource)))
        })
        .count()
}

/// Una entrada por recurso pedido y motivo, solo si algún repositorio la tiene.
fn gaps(repos: &[Repo], resources: &[Resource], data: &[RepoDataStatus]) -> Vec<DataGap> {
    let known = states_by_repo(data);
    requested(resources)
        .flat_map(|resource| {
            let (mut unread, mut denied) = (0, 0);
            for repo in repos {
                match known.get(&(repo.id, resource)) {
                    None => unread += 1,
                    Some(RepoDataState::NoPermission) => denied += 1,
                    // Como en `is_complete`: lo desactivado no es un dato que falte.
                    Some(RepoDataState::Synced | RepoDataState::Unavailable) => {}
                }
            }
            [
                (GapReason::NotSynced, unread),
                (GapReason::NoPermission, denied),
            ]
            .map(|(reason, repos)| DataGap {
                resource: resource.into(),
                reason,
                repos,
            })
        })
        .filter(|gap| gap.repos > 0)
        .collect()
}

fn requested(resources: &[Resource]) -> impl Iterator<Item = RepoResource> {
    RepoResource::ALL
        .into_iter()
        .filter(|&resource| resources.contains(&resource.into()))
}

fn states_by_repo(data: &[RepoDataStatus]) -> HashMap<(RepoId, RepoResource), RepoDataState> {
    data.iter()
        .map(|status| ((status.repo, status.resource), status.state))
        .collect()
}
