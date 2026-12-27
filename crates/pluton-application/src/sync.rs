//! Sincronización completa: una pasada. Cuándo repetirla lo decide el planificador (T5).

use pluton_domain::access::AccessState;
use pluton_domain::account::Account;
use pluton_domain::id::AccountId;
use pluton_domain::labels::LabelRules;
use pluton_domain::repo::Repo;
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    AlertSource, CiSource, Clock, ConfigRepository, DataRepository, DeploymentSource, FetchError,
    IdentityProvider, PullRequestSource, RepoResource, RepoSource, RepoUpdate, SecretError,
    SecretStore,
};
use crate::scope;

pub struct SyncData<'a, I, G, S, D, C, K> {
    pub identity: &'a I,
    pub github: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceFailure {
    pub account_id: AccountId,
    pub resource: Resource,
    pub error: SyncError,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncReport {
    /// El llavero falló: no se volvió a consultar en esta pasada.
    pub keyring: Option<SecretError>,
    pub failures: Vec<SourceFailure>,
}

/// Anota el resultado de cada fuente sin perder la fecha del último éxito.
pub(crate) struct Recorder<'a, D, K> {
    data: &'a D,
    clock: &'a K,
    ctx: &'a Context,
    previous: Vec<SyncState>,
    pub(crate) failures: Vec<SourceFailure>,
}

impl<'a, D: DataRepository, K: Clock> Recorder<'a, D, K> {
    pub(crate) async fn new(data: &'a D, clock: &'a K, ctx: &'a Context) -> Result<Self, AppError> {
        Ok(Self {
            data,
            clock,
            ctx,
            previous: data.sync_states(ctx).await?,
            failures: Vec::new(),
        })
    }

    pub(crate) async fn record(
        &mut self,
        account_id: AccountId,
        resource: Resource,
        error: Option<SyncError>,
    ) -> Result<(), AppError> {
        let now = self.clock.now();
        let last_ok = match error {
            None => Some(now),
            Some(_) => self
                .previous
                .iter()
                .find(|state| state.account_id == account_id && state.resource == resource)
                .and_then(|state| state.last_ok),
        };
        if let Some(error) = error {
            self.failures.push(SourceFailure {
                account_id,
                resource,
                error,
            });
        }
        let state = SyncState {
            account_id,
            resource,
            last_ok,
            last_error: error.map(|error| SyncFailure { error, at: now }),
        };
        self.data.save_sync_state(self.ctx, state).await?;
        Ok(())
    }

    async fn record_all(&mut self, account: AccountId, error: SyncError) -> Result<(), AppError> {
        for resource in Resource::ALL {
            self.record(account, resource, Some(error)).await?;
        }
        Ok(())
    }
}

/// Guarda lo que respondió una fuente para un repositorio y devuelve el fallo que hay que anotar.
///
/// «No disponible» no es un fallo; «sin permiso» sí, para que no parezca que todo va bien.
pub(crate) async fn store<D: DataRepository>(
    data: &D,
    ctx: &Context,
    repo: &Repo,
    resource: RepoResource,
    fetched: Result<RepoUpdate, FetchError>,
) -> Result<Option<SyncError>, AppError> {
    let (update, error) = match fetched {
        Ok(update) => (update, None),
        Err(FetchError::NoPermission) => (
            RepoUpdate::NoPermission(resource),
            Some(SyncError::Forbidden),
        ),
        Err(FetchError::Unavailable) => (RepoUpdate::Unavailable(resource), None),
        Err(FetchError::Failed(error)) => return Ok(Some(error)),
    };
    data.save_repo_data(ctx, repo.id, update).await?;
    Ok(error)
}

/// Tras estos errores, seguir pidiendo solo empeora las cosas.
pub(crate) fn stops_account(error: SyncError) -> bool {
    matches!(error, SyncError::Unauthorized | SyncError::RateLimited)
}

fn to_sync_error(error: FetchError) -> SyncError {
    match error {
        FetchError::NoPermission => SyncError::Forbidden,
        // La identidad y la lista de repositorios existen siempre.
        FetchError::Unavailable => SyncError::InvalidResponse,
        FetchError::Failed(error) => error,
    }
}

pub(crate) async fn set_access<D: DataRepository>(
    data: &D,
    ctx: &Context,
    account: &mut Account,
    access: AccessState,
) -> Result<(), AppError> {
    account.access = access;
    data.save_account(ctx, account).await?;
    Ok(())
}

impl<I, G, S, D, C, K> SyncData<'_, I, G, S, D, C, K>
where
    I: IdentityProvider,
    G: RepoSource + AlertSource + PullRequestSource + CiSource + DeploymentSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    /// Los fallos de las fuentes no son un error: quedan en el informe y en el estado de sincronización, y los datos
    /// anteriores se conservan.
    ///
    /// # Errors
    ///
    /// Si falla la configuración (entonces no se consulta nada), la caché o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context) -> Result<SyncReport, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::accounts(self.data, ctx).await?;
        let mut recorder = Recorder::new(self.data, self.clock, ctx).await?;
        let mut keyring = None;

        for mut account in accounts {
            if rules.is_owner_excluded(&account.owner) {
                self.data.replace_repos(ctx, account.id, &[]).await?;
                continue;
            }
            let token = match keyring {
                Some(error) => Err(error),
                None => self.secrets.token(ctx, &account.owner).await,
            };
            match token {
                Ok(Some(token)) => {
                    self.sync_account(ctx, &rules, &mut recorder, account, &token)
                        .await?;
                }
                Ok(None) => {
                    set_access(self.data, ctx, &mut account, AccessState::Unauthorized).await?;
                    recorder
                        .record_all(account.id, SyncError::Unauthorized)
                        .await?;
                }
                Err(error) => {
                    keyring = Some(error);
                    if error == SecretError::Locked {
                        set_access(self.data, ctx, &mut account, AccessState::KeyringLocked)
                            .await?;
                    }
                    recorder.record_all(account.id, SyncError::Keyring).await?;
                }
            }
        }

        Ok(SyncReport {
            keyring,
            failures: recorder.failures,
        })
    }

    async fn sync_account(
        &self,
        ctx: &Context,
        rules: &LabelRules,
        recorder: &mut Recorder<'_, D, K>,
        mut account: Account,
        token: &SecretString,
    ) -> Result<(), AppError> {
        let identity = match self.identity.identify(&account.owner, token).await {
            Ok(identity) => identity,
            Err(error) => {
                return self
                    .fail_account(ctx, recorder, account, to_sync_error(error))
                    .await;
            }
        };
        // El nombre ya es de otra cuenta de GitHub: sus datos no son los de esta.
        if identity.id != account.id {
            return self
                .fail_account(ctx, recorder, account, SyncError::Forbidden)
                .await;
        }
        account.expires_at = identity.expires_at;
        set_access(self.data, ctx, &mut account, identity.access).await?;

        let mut repos = match self.github.repos(&account, token).await {
            Ok(repos) => repos,
            Err(error) => {
                return self
                    .fail_account(ctx, recorder, account, to_sync_error(error))
                    .await;
            }
        };
        repos.retain(|repo| !rules.is_excluded(&repo.owner, &repo.name));
        self.data.replace_repos(ctx, account.id, &repos).await?;
        recorder.record(account.id, Resource::Repos, None).await?;

        let mut stopped = None;
        for resource in RepoResource::ALL {
            let mut failure = stopped;
            for repo in &repos {
                if stopped.is_some() {
                    break;
                }
                let fetched = self.fetch(resource, repo, token).await;
                if let Some(error) = store(self.data, ctx, repo, resource, fetched).await? {
                    failure = Some(error);
                    stopped = Some(error).filter(|&error| stops_account(error));
                }
            }
            recorder
                .record(account.id, resource.into(), failure)
                .await?;
        }
        if stopped == Some(SyncError::Unauthorized) {
            set_access(self.data, ctx, &mut account, AccessState::Unauthorized).await?;
        }
        Ok(())
    }

    async fn fail_account(
        &self,
        ctx: &Context,
        recorder: &mut Recorder<'_, D, K>,
        mut account: Account,
        error: SyncError,
    ) -> Result<(), AppError> {
        if error == SyncError::Unauthorized {
            set_access(self.data, ctx, &mut account, AccessState::Unauthorized).await?;
        }
        recorder.record_all(account.id, error).await
    }

    async fn fetch(
        &self,
        resource: RepoResource,
        repo: &Repo,
        token: &SecretString,
    ) -> Result<RepoUpdate, FetchError> {
        let github = self.github;
        Ok(match resource {
            RepoResource::DependabotAlerts => {
                RepoUpdate::DependabotAlerts(github.dependabot_alerts(repo, token).await?)
            }
            RepoResource::SecretAlerts => {
                RepoUpdate::SecretAlerts(github.secret_alerts(repo, token).await?)
            }
            RepoResource::PullRequests => {
                RepoUpdate::PullRequests(github.open_pull_requests(repo, token).await?)
            }
            RepoResource::Runs => RepoUpdate::Runs(github.runs(repo, token).await?),
            RepoResource::Deployments => {
                RepoUpdate::Deployments(github.deployments(repo, token).await?)
            }
        })
    }
}
