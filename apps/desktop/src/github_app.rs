//! «Conectar con GitHub» sobre el núcleo abierto. El código de dispositivo no sale de Rust: la interfaz solo recibe lo
//! que la persona tiene que escribir en GitHub.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pluton_adapters::{BUILT_APP_SLUG, BUILT_CLIENT_ID, DeviceFlow, LocalState};
use pluton_application::ports::{ConfigRepository, SecretStore};
use pluton_application::{
    AppError, AuthError, Context, DeviceAuthorizer, DeviceCode, GitHubApp, LoginError, SessionState,
};
use pluton_contract::{
    ConnectedAccountDto, DeviceCodeDto, ErrorCodeDto, FeatureCodeDto, FeatureErrorCodeDto,
    GitHubAppDto, GitHubInstallationDto,
};
use pluton_domain::account::is_owner_name;
use pluton_domain::preferences::GitHubAppSettings;
use tokio::sync::Notify;

use crate::backend::{Core, Ports, code};

pub type GitHubFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, FeatureCodeDto>> + Send + 'a>>;

/// El código pendiente, para qué aplicación y con qué dejar de esperar.
#[derive(Clone)]
struct Pending {
    device: Arc<DeviceCode>,
    client_id: String,
    cancel: Arc<Notify>,
}

#[derive(Default)]
pub struct Login(Mutex<Option<Pending>>);

impl Login {
    fn replace(&self, next: Option<Pending>) {
        let mut pending = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(previous) = std::mem::replace(&mut *pending, next) {
            previous.cancel.notify_one();
        }
    }

    fn pending(&self) -> Option<Pending> {
        let pending = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        pending.clone()
    }
}

pub trait GitHubAppBackend {
    fn github_app(&self) -> GitHubFuture<'_, GitHubAppDto>;
    fn start_login(&self) -> GitHubFuture<'_, DeviceCodeDto>;
    fn wait_login(&self) -> GitHubFuture<'_, ()>;
    fn cancel_login(&self);
    fn installations(&self) -> GitHubFuture<'_, Vec<GitHubInstallationDto>>;
    fn connect_with_github<'a>(&'a self, owner: &'a str) -> GitHubFuture<'a, ConnectedAccountDto>;
    fn sign_out_github(&self) -> GitHubFuture<'_, ()>;
    /// Antes de cerrar: que acabe de guardarse la sesión renovada.
    fn settle_session(&self, limit: Duration) -> GitHubFuture<'_, ()>;
}

fn app_code(error: AppError) -> FeatureCodeDto {
    code(error).into()
}

fn login_code(error: LoginError) -> FeatureCodeDto {
    use FeatureErrorCodeDto as Own;
    match error {
        LoginError::App(error) => app_code(error),
        LoginError::Auth(AuthError::Network) => ErrorCodeDto::Network.into(),
        LoginError::Auth(AuthError::InvalidResponse) => ErrorCodeDto::InvalidResponse.into(),
        LoginError::Auth(AuthError::Rejected | AuthError::Revoked) => Own::GithubAppRejected.into(),
        LoginError::Expired => Own::GithubAppExpired.into(),
        LoginError::Denied => Own::GithubAppDenied.into(),
        LoginError::Cancelled => Own::GithubAppCancelled.into(),
    }
}

type UseCase<'a, P> = GitHubApp<
    'a,
    <P as Ports>::GitHub,
    <P as Ports>::Secrets,
    <P as Ports>::Data,
    <P as Ports>::Config,
    DeviceFlow,
    <P as Ports>::Clock,
    LocalState,
>;

impl<P: Ports> Core<P> {
    fn app(&self) -> UseCase<'_, P> {
        GitHubApp {
            identity: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            authorizer: &self.device,
            clock: &self.clock,
            lock: &self.state,
        }
    }

    /// Lo escrito en `config.toml`, o lo de la compilación.
    async fn app_identifiers(&self) -> Result<GitHubAppSettings, FeatureCodeDto> {
        let preferences = self.config.preferences(&Context::local()).await;
        let written = preferences
            .map_err(|error| app_code(error.into()))?
            .github_app;
        Ok(GitHubAppSettings {
            client_id: written
                .client_id
                .or_else(|| BUILT_CLIENT_ID.map(str::to_owned)),
            slug: written.slug.or_else(|| BUILT_APP_SLUG.map(str::to_owned)),
        })
    }

    async fn client_id(&self) -> Result<String, FeatureCodeDto> {
        let identifiers = self.app_identifiers().await?;
        identifiers
            .client_id
            .filter(|id| !id.is_empty())
            .ok_or_else(|| FeatureErrorCodeDto::GithubAppNotConfigured.into())
    }
}

impl<P: Ports> GitHubAppBackend for Core<P> {
    fn settle_session(&self, limit: Duration) -> GitHubFuture<'_, ()> {
        Box::pin(async move {
            self.secrets.settle(limit).await;
            Ok(())
        })
    }

    fn github_app(&self) -> GitHubFuture<'_, GitHubAppDto> {
        Box::pin(async move {
            let identifiers = self.app_identifiers().await?;
            let configured = identifiers.client_id.is_some();
            // Sin configurar no se toca el llavero.
            let session = if configured {
                self.app()
                    .session(&Context::local())
                    .await
                    .map_err(app_code)?
            } else {
                SessionState::None
            };
            Ok(GitHubAppDto {
                configured,
                session: session.into(),
                install_url: identifiers
                    .slug
                    .map(|slug| format!("https://github.com/apps/{slug}/installations/new")),
            })
        })
    }

    fn start_login(&self) -> GitHubFuture<'_, DeviceCodeDto> {
        Box::pin(async move {
            let client_id = self.client_id().await?;
            self.login.replace(None);
            let started = self.device.start(&client_id).await;
            let device = Arc::new(started.map_err(|error| login_code(error.into()))?);
            let shown = DeviceCodeDto::from(device.as_ref());
            self.login.replace(Some(Pending {
                device,
                client_id,
                cancel: Arc::new(Notify::new()),
            }));
            Ok(shown)
        })
    }

    fn wait_login(&self) -> GitHubFuture<'_, ()> {
        Box::pin(async move {
            let pending = self
                .login
                .pending()
                .ok_or_else(|| FeatureCodeDto::from(FeatureErrorCodeDto::GithubAppExpired))?;
            self.app()
                .wait(
                    &Context::local(),
                    &pending.client_id,
                    &pending.device,
                    pending.cancel.notified(),
                )
                .await
                .map_err(login_code)
        })
    }

    fn cancel_login(&self) {
        self.login.replace(None);
    }

    fn installations(&self) -> GitHubFuture<'_, Vec<GitHubInstallationDto>> {
        Box::pin(async move {
            let found = self.app().installations(&Context::local()).await;
            Ok(found
                .map_err(app_code)?
                .into_iter()
                .map(Into::into)
                .collect())
        })
    }

    fn connect_with_github<'a>(&'a self, owner: &'a str) -> GitHubFuture<'a, ConnectedAccountDto> {
        Box::pin(async move {
            if !is_owner_name(owner) {
                return Err(ErrorCodeDto::InvalidOwner.into());
            }
            let connected = self
                .app()
                .connect(&Context::local(), owner)
                .await
                .map_err(app_code)?;
            Ok(ConnectedAccountDto {
                account: self.account(connected.account).await?,
                readable: connected.readable.into_iter().map(Into::into).collect(),
            })
        })
    }

    fn sign_out_github(&self) -> GitHubFuture<'_, ()> {
        Box::pin(async move {
            // Un inicio de sesión a medias tampoco sigue.
            self.login.replace(None);
            let done = self.app().sign_out(&Context::local()).await;
            done.map_err(app_code)
        })
    }
}
