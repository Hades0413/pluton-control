//! Actuar en GitHub y usar un mismo token para varios propietarios: sus órdenes, finas, y lo que piden al núcleo.

use std::sync::Arc;

use pluton_application::ports::{FetchError, WriteError};
use pluton_application::{ActOnGitHub, AppError, ConnectAccount, Context, RemoteError, ReuseToken};
use pluton_contract::{
    CommandErrorDto, ConnectedAccountDto, ErrorCodeDto, RemoteActionDto, RemoteDoneDto,
    RemoteEntryDto, RemotePowersDto,
};
use pluton_domain::account::is_owner_name;
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::remote::RemoteAction;
use tauri::State;

use crate::backend::{Core, Ports, Reply, code};
use crate::session::{Session, parse_id};

type Answer<T> = Result<T, CommandErrorDto>;
type App<'a> = State<'a, Arc<Session>>;

/// Lo que las acciones piden al núcleo, sin saber con qué adaptadores.
pub trait RemoteBackend: Send + Sync {
    fn remote_powers(&self, repo: RepoId) -> Reply<'_, RemotePowersDto>;
    fn act_on_github(&self, repo: RepoId, action: RemoteAction) -> Reply<'_, RemoteDoneDto>;
    fn remote_history(&self) -> Reply<'_, Vec<RemoteEntryDto>>;
    /// Los propietarios sin conectar a los que llega el token de una cuenta.
    fn token_owners(&self, account: AccountId) -> Reply<'_, Vec<String>>;
    fn connect_same_token<'a>(
        &'a self,
        account: AccountId,
        owner: &'a str,
    ) -> Reply<'a, ConnectedAccountDto>;
}

fn remote_code(error: RemoteError) -> ErrorCodeDto {
    match error {
        // Leer sí se podía: lo que falta es permiso para escribir.
        RemoteError::Write(WriteError::Fetch(FetchError::NoPermission)) => {
            ErrorCodeDto::RemoteForbidden
        }
        RemoteError::Write(WriteError::Fetch(error)) => code(AppError::Source(error)),
        RemoteError::App(error) => code(error),
        RemoteError::Invalid => ErrorCodeDto::RemoteInvalid,
        RemoteError::Credential => ErrorCodeDto::RemoteCredential,
        RemoteError::NotReady | RemoteError::Write(WriteError::NotMergeable) => {
            ErrorCodeDto::RemoteNotReady
        }
        RemoteError::HeadMoved | RemoteError::Write(WriteError::HeadMoved) => {
            ErrorCodeDto::RemoteHeadMoved
        }
        RemoteError::LabelLocked => ErrorCodeDto::RemoteLabelLocked,
        RemoteError::NotRecorded => ErrorCodeDto::RemoteNotRecorded,
        RemoteError::Write(WriteError::Uncertain) => ErrorCodeDto::RemoteUncertain,
        RemoteError::Write(WriteError::OwnPull) => ErrorCodeDto::RemoteOwnPull,
        RemoteError::Write(WriteError::AlreadyExists) => ErrorCodeDto::RemoteAlreadyExists,
        RemoteError::Write(WriteError::NothingToMerge) => ErrorCodeDto::RemoteNothingToMerge,
        RemoteError::Write(WriteError::RunState) => ErrorCodeDto::RemoteRunState,
        RemoteError::Write(WriteError::Rejected) => ErrorCodeDto::RemoteRejected,
    }
}

type Actions<'a, P> = ActOnGitHub<
    'a,
    <P as Ports>::GitHub,
    <P as Ports>::Secrets,
    <P as Ports>::Data,
    <P as Ports>::Config,
    <P as Ports>::Clock,
    pluton_adapters::LocalState,
>;

impl<P: Ports> Core<P> {
    fn remote(&self) -> Actions<'_, P> {
        ActOnGitHub {
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
            journal: &self.state,
        }
    }

    fn reuse(&self) -> ReuseToken<'_, P::GitHub, P::Secrets, P::Data, P::Config> {
        ReuseToken {
            connect: ConnectAccount {
                identity: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
            },
        }
    }
}

impl<P: Ports> RemoteBackend for Core<P> {
    fn remote_powers(&self, repo: RepoId) -> Reply<'_, RemotePowersDto> {
        Box::pin(async move {
            let powers = self.remote().powers(&Context::local(), repo).await;
            Ok(powers.map_err(code)?.into())
        })
    }

    fn act_on_github(&self, repo: RepoId, action: RemoteAction) -> Reply<'_, RemoteDoneDto> {
        Box::pin(async move {
            let created = self
                .remote()
                .execute(&Context::local(), repo, &action)
                .await
                .map_err(remote_code)?;
            Ok(RemoteDoneDto { created })
        })
    }

    fn remote_history(&self) -> Reply<'_, Vec<RemoteEntryDto>> {
        Box::pin(async move {
            let entries = self.remote().history(&Context::local()).await;
            Ok(entries.map_err(code)?.into_iter().map(Into::into).collect())
        })
    }

    fn token_owners(&self, account: AccountId) -> Reply<'_, Vec<String>> {
        Box::pin(async move {
            self.reuse()
                .candidates(&Context::local(), account)
                .await
                .map_err(code)
        })
    }

    fn connect_same_token<'a>(
        &'a self,
        account: AccountId,
        owner: &'a str,
    ) -> Reply<'a, ConnectedAccountDto> {
        Box::pin(async move {
            if !is_owner_name(owner) {
                return Err(ErrorCodeDto::InvalidOwner);
            }
            let connected = self
                .reuse()
                .execute(&Context::local(), account, owner)
                .await
                .map_err(code)?;
            Ok(ConnectedAccountDto {
                account: self.account(connected.account).await?,
                readable: connected.readable.into_iter().map(Into::into).collect(),
            })
        })
    }
}

#[tauri::command]
pub async fn get_remote_powers(session: App<'_>, repo_id: String) -> Answer<RemotePowersDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    Ok(session.running().await?.backend.remote_powers(repo).await?)
}

/// La única orden que cambia algo en GitHub. La confirmación la pide antes la ventana.
#[tauri::command]
pub async fn act_on_github(
    session: App<'_>,
    repo_id: String,
    action: RemoteActionDto,
) -> Answer<RemoteDoneDto> {
    let repo = RepoId(parse_id(&repo_id)?);
    let action = action.into_action().ok_or(ErrorCodeDto::InvalidId)?;
    Ok(session.act_on_github(repo, action).await?)
}

#[tauri::command]
pub async fn get_remote_history(session: App<'_>) -> Answer<Vec<RemoteEntryDto>> {
    Ok(session.running().await?.backend.remote_history().await?)
}

#[tauri::command]
pub async fn list_token_owners(session: App<'_>, account_id: String) -> Answer<Vec<String>> {
    let account = AccountId(parse_id(&account_id)?);
    Ok(session
        .running()
        .await?
        .backend
        .token_owners(account)
        .await?)
}

#[tauri::command]
pub async fn connect_same_token(
    session: App<'_>,
    account_id: String,
    owner: String,
) -> Answer<ConnectedAccountDto> {
    let account = AccountId(parse_id(&account_id)?);
    Ok(session.connect_same_token(account, &owner).await?)
}
