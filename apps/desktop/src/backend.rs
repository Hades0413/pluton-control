//! Los casos de uso sobre unos adaptadores concretos, listos para las órdenes. Sin Tauri: en las pruebas, falsos.

use std::future::Future;
use std::pin::Pin;

use pluton_application::ports::{
    AlertSource, CiSource, Clock, ConfigRepository, DataRepository, DeploymentSource, FetchError,
    IdentityProvider, PullRequestSource, RepoSource, SecretError, SecretStore,
};
use pluton_application::{
    AppError, ConnectAccount, Context, DisconnectAccount, GetDataStatus, ListAccounts, ReadStepLog,
    RunDetail, SecretString, StepRef,
};
use pluton_contract::{
    AccountDto, AccountsReportDto, CiReportDto, ConnectedAccountDto, DataStatusDto, ErrorCodeDto,
    RemovedAccountDto, ReposReportDto, RunDetailDto, RunDto, RunUpdateDto, StepLogDto,
    TodayReportDto, views,
};
use pluton_domain::account::{is_owner_name, is_token_shaped};
use pluton_domain::id::AccountId;
use pluton_domain::sync::{Resource, SyncError};
use pluton_domain::time::Timestamp;
use secrecy::ExposeSecret;

/// Los adaptadores con los que se monta la aplicación.
pub trait Ports: 'static {
    type GitHub: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource;
    type Secrets: SecretStore;
    type Data: DataRepository;
    type Config: ConfigRepository;
    type Clock: Clock;
}

/// Los adaptadores, creados una sola vez.
pub struct Core<P: Ports> {
    pub github: P::GitHub,
    pub secrets: P::Secrets,
    pub data: P::Data,
    pub config: P::Config,
    pub clock: P::Clock,
    /// La caché anterior no servía y se ha creado de nuevo.
    pub cache_recreated: bool,
}

pub type Reply<'a, T> = Pin<Box<dyn Future<Output = Result<T, ErrorCodeDto>> + Send + 'a>>;

/// Lo que las órdenes piden al núcleo, sin saber con qué adaptadores.
pub trait Backend: Send + Sync {
    fn cache_recreated(&self) -> bool;
    fn now(&self) -> Timestamp;
    fn today(&self) -> Reply<'_, TodayReportDto>;
    fn repos(&self) -> Reply<'_, ReposReportDto>;
    fn ci(&self) -> Reply<'_, CiReportDto>;
    fn data_status(&self) -> Reply<'_, DataStatusDto>;
    fn accounts(&self) -> Reply<'_, AccountsReportDto>;
    fn connect<'a>(&'a self, owner: &'a str, token: SecretString)
    -> Reply<'a, ConnectedAccountDto>;
    fn disconnect(&self, account: AccountId) -> Reply<'_, RemovedAccountDto>;
    fn step_log(&self, step: StepRef) -> Reply<'_, StepLogDto>;
}

/// El código estable de cada fallo de un caso de uso.
pub fn code(error: AppError) -> ErrorCodeDto {
    match error {
        AppError::Secret(SecretError::Locked) => ErrorCodeDto::KeyringLocked,
        AppError::Secret(SecretError::Unavailable) => ErrorCodeDto::KeyringUnavailable,
        AppError::Data(_) => ErrorCodeDto::Data,
        AppError::Config(_) => ErrorCodeDto::Config,
        AppError::Source(FetchError::NoPermission) => ErrorCodeDto::Forbidden,
        AppError::Source(FetchError::Unavailable) => ErrorCodeDto::SourceUnavailable,
        AppError::Source(FetchError::Failed(error)) => match error {
            SyncError::Network => ErrorCodeDto::Network,
            SyncError::RateLimited => ErrorCodeDto::RateLimited,
            SyncError::Unauthorized => ErrorCodeDto::Unauthorized,
            SyncError::Forbidden => ErrorCodeDto::Forbidden,
            SyncError::Server => ErrorCodeDto::Server,
            SyncError::InvalidResponse => ErrorCodeDto::InvalidResponse,
            SyncError::Keyring => ErrorCodeDto::KeyringUnavailable,
        },
        AppError::MissingToken => ErrorCodeDto::MissingToken,
        AppError::AccountRequired => ErrorCodeDto::Internal,
        AppError::AccountNotFound | AppError::NotFound => ErrorCodeDto::NotFound,
        AppError::OwnerExcluded => ErrorCodeDto::OwnerExcluded,
    }
}

/// Lo que se envía a quien mira una ejecución.
pub fn run_update(
    latest: Result<RunDetail, AppError>,
    finished: bool,
    now: Timestamp,
) -> RunUpdateDto {
    match latest {
        Ok(detail) => RunUpdateDto::Detail {
            detail: Box::new(RunDetailDto {
                repo: (&detail.repo).into(),
                run: RunDto::new(detail.run, detail.estimate, None, now),
                jobs: detail.jobs.into_iter().map(Into::into).collect(),
                jobs_updated_at: detail.jobs_updated_at.map(|at| at.0),
                error: detail
                    .refresh_error
                    .and_then(AppError::sync_error)
                    .map(Into::into),
                finished,
            }),
        },
        Err(error) => RunUpdateDto::Failed {
            error: code(error),
            finished,
        },
    }
}

impl<P: Ports> Core<P> {
    async fn status(&self, resources: &[Resource]) -> Result<DataStatusDto, AppError> {
        let status = GetDataStatus {
            data: &self.data,
            config: &self.config,
        }
        .execute(&Context::local(), resources)
        .await?;
        Ok(DataStatusDto::new(&status, self.clock.now()))
    }
}

impl<P: Ports> Backend for Core<P> {
    fn cache_recreated(&self) -> bool {
        self.cache_recreated
    }

    fn now(&self) -> Timestamp {
        self.clock.now()
    }

    fn today(&self) -> Reply<'_, TodayReportDto> {
        Box::pin(async move {
            let status = self.status(&Resource::ALL).await.map_err(code)?;
            views::today_report(
                &self.data,
                &self.config,
                &self.clock,
                &Context::local(),
                status,
            )
            .await
            .map_err(code)
        })
    }

    fn repos(&self) -> Reply<'_, ReposReportDto> {
        Box::pin(async move {
            let status = self.status(&views::REPO_VIEW).await.map_err(code)?;
            views::repos_report(&self.data, &self.config, &Context::local(), status)
                .await
                .map_err(code)
        })
    }

    fn ci(&self) -> Reply<'_, CiReportDto> {
        Box::pin(async move {
            let status = self.status(&views::CI_VIEW).await.map_err(code)?;
            views::ci_report(
                &self.github,
                &self.secrets,
                &self.data,
                &self.config,
                &self.clock,
                &Context::local(),
                status,
            )
            .await
            .map_err(code)
        })
    }

    fn data_status(&self) -> Reply<'_, DataStatusDto> {
        Box::pin(async move { self.status(&Resource::ALL).await.map_err(code) })
    }

    fn accounts(&self) -> Reply<'_, AccountsReportDto> {
        Box::pin(async move {
            let accounts = ListAccounts { data: &self.data }
                .execute(&Context::local())
                .await
                .map_err(code)?;
            Ok(AccountsReportDto {
                accounts: accounts.into_iter().map(AccountDto::from).collect(),
            })
        })
    }

    fn connect<'a>(
        &'a self,
        owner: &'a str,
        token: SecretString,
    ) -> Reply<'a, ConnectedAccountDto> {
        Box::pin(async move {
            if !is_owner_name(owner) {
                return Err(ErrorCodeDto::InvalidOwner);
            }
            // Al pegar suelen colarse espacios o un salto de línea.
            let token = SecretString::from(token.expose_secret().trim());
            if !is_token_shaped(token.expose_secret()) {
                return Err(ErrorCodeDto::InvalidToken);
            }
            let use_case = ConnectAccount {
                identity: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let connected = use_case
                .execute(&Context::local(), owner, token)
                .await
                .map_err(code)?;
            Ok(ConnectedAccountDto {
                account: connected.account.into(),
                readable: connected.readable.into_iter().map(Into::into).collect(),
            })
        })
    }

    fn disconnect(&self, account: AccountId) -> Reply<'_, RemovedAccountDto> {
        Box::pin(async move {
            let ctx = Context::local().for_account(account);
            let owner = ListAccounts { data: &self.data }
                .execute(&ctx)
                .await
                .map_err(code)?
                .pop()
                .ok_or(ErrorCodeDto::NotFound)?
                .owner;
            DisconnectAccount {
                secrets: &self.secrets,
                data: &self.data,
            }
            .execute(&ctx)
            .await
            .map_err(code)?;
            Ok(RemovedAccountDto { owner })
        })
    }

    fn step_log(&self, step: StepRef) -> Reply<'_, StepLogDto> {
        Box::pin(async move {
            let use_case = ReadStepLog {
                ci: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let log = use_case
                .execute(&Context::local(), step)
                .await
                .map_err(code)?;
            Ok(log.into())
        })
    }
}
