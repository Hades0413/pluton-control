//! Una pasada de sincronización, completa o de parte de los datos. Cuándo repetirla lo decide el planificador.

use std::collections::{HashMap, HashSet};

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use pluton_domain::access::AccessState;
use pluton_domain::account::Account;
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::labels::LabelRules;
use pluton_domain::repo::Repo;
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    AlertSource, CiSource, Clock, ConfigRepository, DataRepository, DeploymentSource, FetchError,
    IdentityProvider, PullRequestSource, RepoResource, RepoSource, RepoUpdate, SecretError,
    SecretStore,
};
use crate::scope;

/// Repositorios que se leen a la vez. El cliente de GitHub deja sitio para lo que pida la ventana mientras tanto.
const PARALLEL: usize = 4;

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

/// Qué pedir en una pasada parcial. Las cuentas sin nada que pedir no se tocan.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncScope {
    /// Cuentas cuyo token se valida y cuya lista de repositorios se actualiza.
    pub discover: HashSet<AccountId>,
    /// Datos de repositorios que ya están en la caché.
    pub items: HashSet<(RepoId, RepoResource)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncReport {
    /// El llavero falló: no se volvió a consultar en esta pasada.
    pub keyring: Option<SecretError>,
    pub failures: Vec<SourceFailure>,
}

/// Anota el resultado de cada fuente sin perder la fecha del último éxito.
///
/// Una fuente tiene error mientras alguno de sus repositorios tenga un fallo sin resolver. Esos fallos se guardan en la
/// caché y los borra la siguiente lectura buena del dato.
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

    fn previous(&self, account_id: AccountId, resource: Resource) -> Option<&SyncState> {
        self.previous
            .iter()
            .find(|state| state.account_id == account_id && state.resource == resource)
    }

    /// Al empezar la pasada la fuente tenía un error.
    pub(crate) fn was_failing(&self, account_id: AccountId, resource: Resource) -> bool {
        self.previous(account_id, resource)
            .is_some_and(|state| state.last_error.is_some())
    }

    /// Deja la fuente con error. La fecha nunca es anterior al último éxito, o no contaría como fallo.
    pub(crate) async fn mark(
        &self,
        account_id: AccountId,
        resource: Resource,
        failure: SyncFailure,
    ) -> Result<(), AppError> {
        let last_ok = self
            .previous(account_id, resource)
            .and_then(|state| state.last_ok);
        let state = SyncState {
            account_id,
            resource,
            last_ok,
            last_error: Some(SyncFailure {
                at: last_ok.map_or(failure.at, |ok| failure.at.max(ok)),
                ..failure
            }),
        };
        self.data.save_sync_state(self.ctx, state).await?;
        Ok(())
    }

    /// Lo que se quería pedir y no se ha intentado sigue pendiente hasta que se lea bien.
    pub(crate) async fn pending(
        &self,
        items: &[(RepoId, RepoResource)],
        error: SyncError,
    ) -> Result<(), AppError> {
        if !items.is_empty() {
            let failure = SyncFailure {
                error,
                at: self.clock.now(),
            };
            self.data
                .save_repo_failures(self.ctx, items, failure)
                .await?;
        }
        Ok(())
    }

    async fn save_ok(
        &self,
        account_id: AccountId,
        resource: Resource,
        at: Timestamp,
    ) -> Result<(), AppError> {
        let state = SyncState {
            account_id,
            resource,
            last_ok: Some(at),
            last_error: None,
        };
        self.data.save_sync_state(self.ctx, state).await?;
        Ok(())
    }

    /// Cierra la fuente de un dato en una cuenta con `repos` repositorios; `failure` es lo que ha fallado en esta
    /// pasada.
    ///
    /// Sin fallos pendientes, la fuente solo se da por buena si todos los repositorios tienen el dato, y su fecha es la
    /// del más antiguo, no la de la pasada.
    pub(crate) async fn finish(
        &mut self,
        account_id: AccountId,
        repos: &[&Repo],
        resource: RepoResource,
        failure: Option<SyncError>,
    ) -> Result<(), AppError> {
        let now = self.clock.now();
        if let Some(error) = failure {
            self.failures.push(SourceFailure {
                account_id,
                resource: resource.into(),
                error,
            });
        }
        let ids: HashSet<RepoId> = repos.iter().map(|repo| repo.id).collect();
        let unresolved = self
            .data
            .repo_failures(self.ctx)
            .await?
            .into_iter()
            .filter(|failed| failed.resource == resource && ids.contains(&failed.repo))
            .map(|failed| failed.failure)
            .max_by_key(|failed| failed.at);
        let current = failure.map(|error| SyncFailure { error, at: now });
        if let Some(failed) = unresolved.or(current) {
            return self.mark(account_id, resource.into(), failed).await;
        }
        let updated: HashMap<RepoId, Timestamp> = self
            .data
            .repo_data_states(self.ctx)
            .await?
            .into_iter()
            .filter(|status| status.resource == resource)
            .filter_map(|status| Some((status.repo, status.updated_at?)))
            .collect();
        let dates: Option<Vec<Timestamp>> = repos
            .iter()
            .map(|repo| updated.get(&repo.id).copied())
            .collect();
        // Sin repositorios no hay datos que puedan ser antiguos.
        if let Some(dates) = dates {
            let oldest = dates.into_iter().min().unwrap_or(now);
            self.save_ok(account_id, resource.into(), oldest).await?;
        }
        Ok(())
    }

    /// Un fallo de la cuenta entera: afecta a todas sus fuentes y deja pendiente lo que se iba a pedir.
    async fn record_all(
        &mut self,
        account_id: AccountId,
        error: SyncError,
        asked: &[(RepoId, RepoResource)],
    ) -> Result<(), AppError> {
        self.pending(asked, error).await?;
        let failure = SyncFailure {
            error,
            at: self.clock.now(),
        };
        for resource in Resource::ALL {
            self.failures.push(SourceFailure {
                account_id,
                resource,
                error,
            });
            self.mark(account_id, resource, failure).await?;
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
    at: Timestamp,
) -> Result<Option<SyncError>, AppError> {
    let (update, error) = match fetched {
        Ok(update) => (Some(update), None),
        Err(FetchError::NoPermission) => (
            Some(RepoUpdate::NoPermission(resource)),
            Some(SyncError::Forbidden),
        ),
        Err(FetchError::Unavailable) => (Some(RepoUpdate::Unavailable(resource)), None),
        Err(FetchError::Failed(error)) => (None, Some(error)),
    };
    if let Some(update) = update {
        data.save_repo_data(ctx, repo.id, update, at).await?;
    }
    if let Some(error) = error {
        let failure = SyncFailure { error, at };
        data.save_repo_failures(ctx, &[(repo.id, resource)], failure)
            .await?;
    }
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
    data.update_account(ctx, account).await?;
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
        self.pass(ctx, None).await
    }

    /// Como [`Self::execute`], pero solo pide lo que dice `scope`.
    ///
    /// # Errors
    ///
    /// Los de [`Self::execute`].
    pub async fn execute_only(
        &self,
        ctx: &Context,
        scope: &SyncScope,
    ) -> Result<SyncReport, AppError> {
        self.pass(ctx, Some(scope)).await
    }

    async fn pass(
        &self,
        ctx: &Context,
        wanted: Option<&SyncScope>,
    ) -> Result<SyncReport, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let hidden = self.config.preferences(ctx).await?.hidden_owners;
        let accounts = scope::accounts(self.data, ctx).await?;
        // Sin descubrimiento se trabaja con los repositorios que ya se conocen.
        let cached = scope::forget_excluded(self.data, ctx, &accounts, &rules).await?;
        let mut recorder = Recorder::new(self.data, self.clock, ctx).await?;
        let mut keyring = None;

        for mut account in accounts {
            let discover = wanted.is_none_or(|wanted| wanted.discover.contains(&account.id));
            let known: Vec<Repo> = cached
                .iter()
                .filter(|repo| repo.account_id == account.id)
                .cloned()
                .collect();
            // Lo que se quiere pedir de lo ya conocido: si la cuenta falla, queda pendiente.
            let asked: Vec<(RepoId, RepoResource)> = known
                .iter()
                .flat_map(|repo| RepoResource::ALL.map(|resource| (repo.id, resource)))
                .filter(|key| wanted.is_none_or(|wanted| wanted.items.contains(key)))
                .collect();
            if !discover && asked.is_empty() {
                continue;
            }
            // Oculto: ni token ni red; la caché se queda como está.
            if rules.is_owner_excluded(&account.owner) || hidden.contains(&account.owner) {
                continue;
            }
            let token = match keyring {
                Some(error) => Err(error),
                None => self.secrets.token(ctx, &account.owner).await,
            };
            match token {
                Ok(Some(token)) => {
                    let repos = (!discover).then_some(known);
                    self.sync_account(
                        ctx,
                        &rules,
                        &mut recorder,
                        account,
                        &token,
                        wanted,
                        repos,
                        &asked,
                    )
                    .await?;
                }
                Ok(None) => {
                    set_access(self.data, ctx, &mut account, AccessState::Unauthorized).await?;
                    recorder
                        .record_all(account.id, SyncError::Unauthorized, &asked)
                        .await?;
                }
                Err(error) => {
                    keyring = Some(error);
                    if error == SecretError::Locked {
                        set_access(self.data, ctx, &mut account, AccessState::KeyringLocked)
                            .await?;
                    }
                    recorder
                        .record_all(account.id, SyncError::Keyring, &asked)
                        .await?;
                }
            }
        }

        Ok(SyncReport {
            keyring,
            failures: recorder.failures,
        })
    }

    /// `known`: repositorios ya conocidos; con `None` se valida el token y se piden.
    #[expect(
        clippy::too_many_arguments,
        reason = "el estado de una pasada, en una función privada"
    )]
    async fn sync_account(
        &self,
        ctx: &Context,
        rules: &LabelRules,
        recorder: &mut Recorder<'_, D, K>,
        mut account: Account,
        token: &SecretString,
        wanted: Option<&SyncScope>,
        known: Option<Vec<Repo>>,
        asked: &[(RepoId, RepoResource)],
    ) -> Result<(), AppError> {
        // La cuenta ha respondido en esta pasada.
        let mut worked = known.is_none();
        let repos = match known {
            Some(repos) => repos,
            None => match self
                .discover(ctx, rules, recorder, &mut account, token, asked)
                .await?
            {
                Some(repos) => repos,
                None => return Ok(()),
            },
        };
        let all: Vec<&Repo> = repos.iter().collect();

        let mut stopped = None;
        let mut skipped = Vec::new();
        for resource in RepoResource::ALL {
            let targets: Vec<&Repo> = all
                .iter()
                .copied()
                .filter(|repo| {
                    wanted.is_none_or(|wanted| wanted.items.contains(&(repo.id, resource)))
                })
                .collect();
            if targets.is_empty() && !all.is_empty() {
                skipped.push(resource);
                continue;
            }
            let mut failure = stopped;
            let mut unread: HashSet<RepoId> = targets.iter().map(|repo| repo.id).collect();
            // Varios a la vez: casi todo el tiempo de una lectura es esperar la respuesta. Se guardan de uno en uno.
            let mut waiting = targets.iter().copied();
            let mut reading = FuturesUnordered::new();
            for repo in waiting.by_ref().take(PARALLEL) {
                reading.push(self.read(resource, repo, token));
            }
            while stopped.is_none()
                && let Some((repo, fetched)) = reading.next().await
            {
                unread.remove(&repo.id);
                let now = self.clock.now();
                let error = store(self.data, ctx, repo, resource, fetched, now).await?;
                worked |= matches!(error, None | Some(SyncError::Forbidden));
                if let Some(error) = error {
                    failure = Some(error);
                    stopped = Some(error).filter(|&error| stops_account(error));
                    // Ya, no al acabar el recurso: si la pasada se corta, el fallo se sigue viendo.
                    let failed = SyncFailure { error, at: now };
                    recorder.mark(account.id, resource.into(), failed).await?;
                }
                if stopped.is_none()
                    && let Some(repo) = waiting.next()
                {
                    reading.push(self.read(resource, repo, token));
                }
            }
            if let Some(error) = stopped {
                let unread: Vec<_> = unread.into_iter().map(|repo| (repo, resource)).collect();
                recorder.pending(&unread, error).await?;
            }
            // Se anota al acabar cada recurso: si la pasada se corta, lo ya terminado no se pierde.
            recorder.finish(account.id, &all, resource, failure).await?;
        }
        // La cuenta vuelve a funcionar: los errores de lo que no tocaba pedir se revisan sin esperar a que toque.
        if worked && stopped.is_none() {
            for resource in skipped {
                if recorder.was_failing(account.id, resource.into()) {
                    recorder.finish(account.id, &all, resource, None).await?;
                }
            }
        }
        if stopped == Some(SyncError::Unauthorized) {
            set_access(self.data, ctx, &mut account, AccessState::Unauthorized).await?;
        }
        Ok(())
    }

    /// Valida el token y actualiza los repositorios. `None` si la cuenta falló y ya quedó anotado.
    async fn discover(
        &self,
        ctx: &Context,
        rules: &LabelRules,
        recorder: &mut Recorder<'_, D, K>,
        account: &mut Account,
        token: &SecretString,
        asked: &[(RepoId, RepoResource)],
    ) -> Result<Option<Vec<Repo>>, AppError> {
        let identity = match self.identity.identify(&account.owner, token).await {
            Ok(identity) => identity,
            Err(error) => {
                self.fail_account(ctx, recorder, account, to_sync_error(error), asked)
                    .await?;
                return Ok(None);
            }
        };
        // El nombre ya es de otra cuenta de GitHub: sus datos no son los de esta.
        if identity.id != account.id {
            self.fail_account(ctx, recorder, account, SyncError::Forbidden, asked)
                .await?;
            return Ok(None);
        }
        account.expires_at = identity.expires_at;
        set_access(self.data, ctx, account, identity.access).await?;

        let mut repos = match self.github.repos(account, token).await {
            Ok(repos) => repos,
            Err(error) => {
                self.fail_account(ctx, recorder, account, to_sync_error(error), asked)
                    .await?;
                return Ok(None);
            }
        };
        repos.retain(|repo| !rules.is_excluded(&repo.owner, &repo.name));
        self.data.replace_repos(ctx, account.id, &repos).await?;
        let now = self.clock.now();
        recorder.save_ok(account.id, Resource::Repos, now).await?;

        Ok(Some(repos))
    }

    async fn fail_account(
        &self,
        ctx: &Context,
        recorder: &mut Recorder<'_, D, K>,
        account: &mut Account,
        error: SyncError,
        asked: &[(RepoId, RepoResource)],
    ) -> Result<(), AppError> {
        if error == SyncError::Unauthorized {
            set_access(self.data, ctx, account, AccessState::Unauthorized).await?;
        }
        recorder.record_all(account.id, error, asked).await
    }

    /// Como [`Self::fetch`], con el repositorio al que responde.
    async fn read<'r>(
        &self,
        resource: RepoResource,
        repo: &'r Repo,
        token: &SecretString,
    ) -> (&'r Repo, Result<RepoUpdate, FetchError>) {
        (repo, self.fetch(resource, repo, token).await)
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
