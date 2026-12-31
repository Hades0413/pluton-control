//! Los casos de uso sobre unos adaptadores concretos, listos para las órdenes. Sin Tauri: en las pruebas, falsos.

use std::future::Future;
use std::pin::Pin;

use pluton_adapters::{AiHttp, BuildInfo, DeviceFlow, LocalNoteFiles, LocalState};

use crate::assistant::{AssistantBackend, Chat};
use crate::extras::TrendsBackend;
use crate::github_app::{GitHubAppBackend, Login};
use crate::planning::{AuditState, PlanningBackend};
use crate::remote::RemoteBackend;
use crate::update::UpdateBackend;
use pluton_application::ports::{
    AdvisorySource, AlertSource, AuditSource, AuditStore, CiSource, Clock, ConfigRepository,
    DataRepository, DeploymentSource, DetailSource, FetchError, IdentityProvider, InsightSource,
    InstallationSource, PackageSource, PlanningStore, PullRequestSource, ReleaseSource,
    RemoteWriter, RepoSource, SecretError, SecretStore, TriageStore, UpdateStore,
};
use pluton_application::{
    AnnounceNews, Announcement, AppError, CheckDependencies, CheckForUpdate, CloneSource,
    Conditions, ConnectAccount, Context, DisconnectAccount, ForgetExcluded, GetAppInfo,
    GetBranchGraph, GetCommit, GetDataStatus, GetDetail, GetRepoOverview, GetRunHistory,
    GetRunInsight, GetWorkflowFile, ListAccounts, PostponeItems, ReadStepLog, RunDetail,
    SecretString, StepRef, restore_items,
};
use pluton_contract::{
    AccountDto, AccountsReportDto, BranchGraphDto, CiReportDto, CommitDetailDto,
    ConnectedAccountDto, DataStatusDto, DependencyAlertDetailDto, ErrorCodeDto,
    GitDependencyReportDto, PullRequestDetailDto, PullsReportDto, RemovedAccountDto,
    RepoOverviewDto, ReposReportDto, RunDetailDto, RunHistoryDto, RunUpdateDto,
    SecretAlertDetailDto, SecretCodeDto, StepLogDto, TodayReportDto, UpdateStatusDto,
    WorkflowFileDto, views,
};
use pluton_domain::account::{is_owner_name, is_token_shaped};
use pluton_domain::git::lockfiles::Declared;
use pluton_domain::id::{AccountId, RepoId, RunId};
use pluton_domain::insight::RunInsight;
use pluton_domain::preferences::HiddenOwners;
use pluton_domain::sync::{Resource, SyncError};
use pluton_domain::time::Timestamp;
use pluton_domain::triage::Postpone;
use secrecy::ExposeSecret;

/// Los adaptadores con los que se monta la aplicación.
pub trait Ports: 'static {
    type GitHub: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource
        + DetailSource
        + InsightSource
        + ReleaseSource
        + PackageSource
        + InstallationSource
        + AuditSource
        + RemoteWriter
        + AdvisorySource;
    type Secrets: SecretStore;
    type Data: DataRepository + UpdateStore + AuditStore;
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
    /// Lo pospuesto y lo ya avisado.
    pub state: LocalState,
    /// La caché anterior no servía y se ha creado de nuevo.
    pub cache_recreated: bool,
    /// El proveedor de IA: solo se usa a petición de la persona y con el asistente encendido.
    pub ai: AiHttp,
    /// La conversación y la petición preparada, solo en memoria.
    pub chat: Chat,
    /// Uno para toda la aplicación: sabe si hay una escritura de la nota en marcha.
    pub note_files: LocalNoteFiles,
    /// El *device flow*; sin *client ID* no se usa.
    pub device: DeviceFlow,
    /// El inicio de sesión a medias, en memoria.
    pub login: Login,
    /// Cómo va la lectura del auditor.
    pub audit: AuditState,
}

pub type Reply<'a, T> = Pin<Box<dyn Future<Output = Result<T, ErrorCodeDto>> + Send + 'a>>;

/// Lo que las órdenes piden al núcleo, sin saber con qué adaptadores.
pub trait Backend:
    AssistantBackend
    + GitHubAppBackend
    + PlanningBackend
    + RemoteBackend
    + TrendsBackend
    + UpdateBackend
    + Send
    + Sync
{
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
    /// Lo que se añade al detalle de una ejecución abierta.
    fn run_insight<'a>(
        &'a self,
        detail: &'a RunDetail,
    ) -> Pin<Box<dyn Future<Output = RunInsight> + Send + 'a>>;
    fn workflow_file(
        &self,
        repo: RepoId,
        run: RunId,
        path: Option<String>,
    ) -> Reply<'_, WorkflowFileDto>;
    fn run_history(&self, repo: RepoId, run: RunId) -> Reply<'_, RunHistoryDto>;
    fn branch_graph(&self, repo: RepoId) -> Reply<'_, BranchGraphDto>;
    fn commit(&self, repo: RepoId, sha: String) -> Reply<'_, CommitDetailDto>;
    /// Propietario y nombre de un repositorio de GitHub que se ve, para clonarlo.
    fn clone_source(&self, repo: RepoId) -> Reply<'_, (String, String)>;
    fn pull_requests(&self) -> Reply<'_, PullsReportDto>;
    fn repo_overview(&self, repo: RepoId) -> Reply<'_, RepoOverviewDto>;
    fn dependency_alert(&self, repo: RepoId, number: u32) -> Reply<'_, DependencyAlertDetailDto>;
    fn secret_alert(&self, repo: RepoId, number: u32) -> Reply<'_, SecretAlertDetailDto>;
    fn secret_code(
        &self,
        repo: RepoId,
        number: u32,
        location: u32,
        expand: u32,
    ) -> Reply<'_, SecretCodeDto>;
    fn pull_request(&self, repo: RepoId, number: u32) -> Reply<'_, PullRequestDetailDto>;
    fn check_update(&self, force: bool) -> Reply<'_, UpdateStatusDto>;
    /// La base de avisos, sin cuenta ni token.
    fn check_dependencies(&self, declared: Declared) -> Reply<'_, GitDependencyReportDto>;
    fn postpone(&self, keys: Vec<String>, how: Postpone) -> Reply<'_, u32>;
    fn restore(&self, keys: Vec<String>) -> Reply<'_, ()>;
    /// Borra ya lo guardado de lo que `labels.toml` excluye.
    fn forget_excluded(&self) -> Reply<'_, ()>;
    /// Olvida lo pospuesto de un propietario desconectado.
    fn forget_owner<'a>(&'a self, owner: &'a str) -> Reply<'a, ()>;
    fn announce(&self, conditions: Conditions) -> Reply<'_, Announcement>;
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
            SyncError::Network | SyncError::Slow => ErrorCodeDto::Network,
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
        AppError::SecretNeedsDate => ErrorCodeDto::SecretNeedsDate,
    }
}

/// Al posponer, lo que falla en el almacén es lo decidido, no la caché.
fn not_stored(error: AppError) -> ErrorCodeDto {
    match code(error) {
        ErrorCodeDto::Data => ErrorCodeDto::StateNotSaved,
        other => other,
    }
}

/// Lo que se envía a quien mira una ejecución.
pub fn run_update(
    latest: Result<RunDetail, AppError>,
    insight: RunInsight,
    finished: bool,
    now: Timestamp,
) -> RunUpdateDto {
    match latest {
        Ok(detail) => RunUpdateDto::Detail {
            detail: Box::new(RunDetailDto::new(detail, insight, finished, now)),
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

    fn details(&self) -> GetDetail<'_, P::GitHub, P::Secrets, P::Data, P::Config> {
        GetDetail {
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
        }
    }

    pub(crate) async fn account(
        &self,
        account: pluton_domain::account::Account,
    ) -> Result<AccountDto, ErrorCodeDto> {
        let hidden = self.hidden().await?;
        Ok(AccountDto::new(account, &hidden))
    }

    async fn hidden(&self) -> Result<HiddenOwners, ErrorCodeDto> {
        let preferences = self.config.preferences(&Context::local()).await;
        Ok(preferences.map_err(|_| ErrorCodeDto::Config)?.hidden_owners)
    }
}

impl<P: Ports> Core<P> {
    async fn repo_ids(&self) -> Result<Vec<RepoId>, ErrorCodeDto> {
        let repos = self.data.repos(&Context::local()).await;
        let repos = repos.map_err(|_| ErrorCodeDto::Data)?;
        Ok(repos.into_iter().map(|repo| repo.id).collect())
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
                &self.state,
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
            let hidden = self.hidden().await?;
            let rules = self.config.label_rules(&Context::local()).await;
            let rules = rules.map_err(|_| ErrorCodeDto::Config)?;
            Ok(AccountsReportDto {
                accounts: accounts
                    .into_iter()
                    .filter(|account| !rules.is_owner_excluded(&account.owner))
                    .map(|account| AccountDto::new(account, &hidden))
                    .collect(),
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
                account: self.account(connected.account).await?,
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

    fn run_insight<'a>(
        &'a self,
        detail: &'a RunDetail,
    ) -> Pin<Box<dyn Future<Output = RunInsight> + Send + 'a>> {
        Box::pin(async move {
            let use_case = GetRunInsight {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            use_case.execute(&Context::local(), detail).await
        })
    }

    fn workflow_file(
        &self,
        repo: RepoId,
        run: RunId,
        path: Option<String>,
    ) -> Reply<'_, WorkflowFileDto> {
        Box::pin(async move {
            let use_case = GetWorkflowFile {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let (repo, file) = use_case
                .execute(&Context::local(), repo, run, path.as_deref())
                .await
                .map_err(code)?;
            Ok(WorkflowFileDto::new(&repo, file))
        })
    }

    fn run_history(&self, repo: RepoId, run: RunId) -> Reply<'_, RunHistoryDto> {
        Box::pin(async move {
            let use_case = GetRunHistory {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let (repo, history) = use_case
                .execute(&Context::local(), repo, run)
                .await
                .map_err(code)?;
            Ok(RunHistoryDto::new(&repo, history))
        })
    }

    fn branch_graph(&self, repo: RepoId) -> Reply<'_, BranchGraphDto> {
        Box::pin(async move {
            let use_case = GetBranchGraph {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let (repo, graph) = use_case
                .execute(&Context::local(), repo)
                .await
                .map_err(code)?;
            Ok(BranchGraphDto::new(&repo, graph))
        })
    }

    fn clone_source(&self, repo: RepoId) -> Reply<'_, (String, String)> {
        Box::pin(async move {
            CloneSource {
                data: &self.data,
                config: &self.config,
            }
            .execute(&Context::local(), repo)
            .await
            .map_err(code)
        })
    }

    fn commit(&self, repo: RepoId, sha: String) -> Reply<'_, CommitDetailDto> {
        Box::pin(async move {
            let use_case = GetCommit {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let (repo, detail) = use_case
                .execute(&Context::local(), repo, &sha)
                .await
                .map_err(code)?;
            Ok(CommitDetailDto::new(&repo, detail))
        })
    }

    fn pull_requests(&self) -> Reply<'_, PullsReportDto> {
        Box::pin(async move {
            let status = self.status(&views::PULLS_VIEW).await.map_err(code)?;
            views::pulls_report(&self.data, &self.config, &Context::local(), status)
                .await
                .map_err(code)
        })
    }

    fn repo_overview(&self, repo: RepoId) -> Reply<'_, RepoOverviewDto> {
        Box::pin(async move {
            let use_case = GetRepoOverview {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            };
            let (repo, profile) = use_case
                .execute(&Context::local(), repo)
                .await
                .map_err(code)?;
            Ok(RepoOverviewDto::new(&repo, profile))
        })
    }

    fn dependency_alert(&self, repo: RepoId, number: u32) -> Reply<'_, DependencyAlertDetailDto> {
        Box::pin(async move {
            let (repo, detail) = self
                .details()
                .dependency_alert(&Context::local(), repo, number)
                .await
                .map_err(code)?;
            Ok(DependencyAlertDetailDto::new(&repo, detail))
        })
    }

    fn secret_alert(&self, repo: RepoId, number: u32) -> Reply<'_, SecretAlertDetailDto> {
        Box::pin(async move {
            let (repo, detail) = self
                .details()
                .secret_alert(&Context::local(), repo, number)
                .await
                .map_err(code)?;
            Ok(SecretAlertDetailDto::new(&repo, detail))
        })
    }

    fn secret_code(
        &self,
        repo: RepoId,
        number: u32,
        location: u32,
        expand: u32,
    ) -> Reply<'_, SecretCodeDto> {
        Box::pin(async move {
            let code = self
                .details()
                .secret_code(&Context::local(), repo, number, location, expand)
                .await
                .map_err(code)?;
            Ok(code.into())
        })
    }

    fn pull_request(&self, repo: RepoId, number: u32) -> Reply<'_, PullRequestDetailDto> {
        Box::pin(async move {
            let (repo, detail, ci) = self
                .details()
                .pull_request(&Context::local(), repo, number)
                .await
                .map_err(code)?;
            Ok(PullRequestDetailDto::new(&repo, detail, ci))
        })
    }

    fn postpone(&self, keys: Vec<String>, how: Postpone) -> Reply<'_, u32> {
        Box::pin(async move {
            let use_case = PostponeItems {
                data: &self.data,
                config: &self.config,
                clock: &self.clock,
                triage: &self.state,
            };
            let done = use_case
                .execute(&Context::local(), &keys, how)
                .await
                .map_err(not_stored)?;
            Ok(u32::try_from(done).unwrap_or(u32::MAX))
        })
    }

    fn restore(&self, keys: Vec<String>) -> Reply<'_, ()> {
        Box::pin(async move {
            restore_items(&self.state, &Context::local(), keys)
                .await
                .map_err(not_stored)
        })
    }

    fn forget_excluded(&self) -> Reply<'_, ()> {
        Box::pin(async move {
            let ctx = Context::local();
            let before = self.repo_ids().await?;
            ForgetExcluded {
                data: &self.data,
                config: &self.config,
                state: &self.state,
            }
            .execute(&ctx)
            .await
            .map_err(code)?;
            // De lo excluido tampoco queda que se decidió conservarlo.
            let gone: Vec<RepoId> = {
                let after = self.repo_ids().await?;
                before
                    .into_iter()
                    .filter(|repo| !after.contains(repo))
                    .collect()
            };
            if !gone.is_empty() {
                self.state
                    .update_planning(&ctx, |planning| {
                        planning.kept.retain(|repo| !gone.contains(repo));
                    })
                    .await
                    .map_err(|_| ErrorCodeDto::StateNotSaved)?;
            }
            Ok(())
        })
    }

    fn forget_owner<'a>(&'a self, owner: &'a str) -> Reply<'a, ()> {
        Box::pin(async move {
            self.state
                .update_triage(&Context::local(), |triage| {
                    triage.forget(|each, _| each.eq_ignore_ascii_case(owner));
                })
                .await
                .map_err(|_| ErrorCodeDto::StateNotSaved)
        })
    }

    fn announce(&self, conditions: Conditions) -> Reply<'_, Announcement> {
        Box::pin(async move {
            AnnounceNews {
                data: &self.data,
                config: &self.config,
                clock: &self.clock,
                state: &self.state,
            }
            .execute(&Context::local(), conditions)
            .await
            .map_err(code)
        })
    }

    fn check_dependencies(&self, declared: Declared) -> Reply<'_, GitDependencyReportDto> {
        Box::pin(async move {
            let report = CheckDependencies {
                source: &self.github,
            }
            .execute(declared)
            .await
            .map_err(code)?;
            Ok(report.into())
        })
    }

    fn check_update(&self, force: bool) -> Reply<'_, UpdateStatusDto> {
        Box::pin(async move {
            let status = CheckForUpdate {
                source: &self.github,
                store: &self.data,
                config: &self.config,
                clock: &self.clock,
            }
            .execute(&Context::local(), force)
            .await
            .map_err(code)?;
            let current = GetAppInfo::new(BuildInfo).execute().version;
            Ok(UpdateStatusDto::new(
                &current,
                status.automatic,
                status.checked,
            ))
        })
    }
}
