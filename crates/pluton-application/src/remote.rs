//! Actuar en GitHub: lo único de la aplicación que cambia algo fuera del equipo. Cada acción la confirma antes la
//! persona, se comprueba aquí con datos recién leídos y queda apuntada **antes** de enviarse.

use pluton_domain::detail::PullState;
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::labels::LabelPolicy;
use pluton_domain::remote::{ActionEntry, ActionOutcome, RemoteAction, RemotePowers, Unsendable};
use pluton_domain::repo::Repo;
use pluton_domain::sync::SyncError;
use secrecy::SecretString;

use crate::accounts::{ConnectAccount, ConnectedAccount};
use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    Clock, ConfigRepository, DataRepository, FetchError, IdentityProvider, RemoteJournal,
    RemoteWriter, SecretStore, WriteError,
};
use crate::scope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RemoteError {
    #[error(transparent)]
    App(#[from] AppError),
    #[error("the action is incomplete or malformed")]
    Invalid,
    #[error("the text carries a credential")]
    Credential,
    /// Es de trabajo o de cliente: hace falta haberlo activado.
    #[error("acting on labeled repositories is off")]
    LabelLocked,
    /// Conflictos, comprobaciones sin acabar o en rojo, aprobaciones que faltan, borrador…
    #[error("the pull request is not ready to be merged")]
    NotReady,
    /// Alguien ha subido commits, o cambiado la rama de destino, desde que se miró.
    #[error("the branch has moved")]
    HeadMoved,
    /// Sin dónde apuntarla, no se hace.
    #[error("the action could not be written down")]
    NotRecorded,
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// Todos solo atienden a repositorios visibles: ni excluidos ni de un propietario oculto.
pub struct ActOnGitHub<'a, G, S, D, C, K, J> {
    pub github: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub journal: &'a J,
}

fn gone(error: FetchError) -> AppError {
    match error {
        FetchError::Unavailable => AppError::NotFound,
        other => other.into(),
    }
}

impl<G, S, D, C, K, J> ActOnGitHub<'_, G, S, D, C, K, J>
where
    G: RemoteWriter,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    J: RemoteJournal,
{
    async fn open(&self, ctx: &Context, repo: RepoId) -> Result<(Repo, SecretString), AppError> {
        let (repo, account) = scope::repo(self.data, self.config, ctx, repo).await?;
        let token = scope::token(self.secrets, ctx, &account).await?;
        Ok((repo, token))
    }

    /// Lo etiquetado como de trabajo o de cliente no se toca salvo que la persona lo haya activado.
    async fn label_locked(&self, ctx: &Context, repo: &Repo) -> Result<bool, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let policy = LabelPolicy::for_labels(&rules.labels_for(&repo.owner, &repo.name));
        Ok(policy.writes_need_opt_in
            && !self.config.preferences(ctx).await?.interface.act_on_labeled)
    }

    /// Solo lee.
    ///
    /// # Errors
    ///
    /// Si el repositorio no es visible, no hay token o falla la petición.
    pub async fn powers(&self, ctx: &Context, repo: RepoId) -> Result<RemotePowers, AppError> {
        let (repo, token) = self.open(ctx, repo).await?;
        let mut powers = self.github.powers(&repo, &token).await.map_err(gone)?;
        // Un archivado es de solo lectura para todos.
        if repo.archived {
            powers.push = false;
        }
        powers.label_locked = self.label_locked(ctx, &repo).await?;
        Ok(powers)
    }

    /// Hace una acción, una sola vez: nunca se repite sola. Devuelve el número del PR creado.
    ///
    /// # Errors
    ///
    /// [`WriteError::Uncertain`] es que se envió y no se sabe si llegó; con cualquier otro, no se ha cambiado nada.
    pub async fn execute(
        &self,
        ctx: &Context,
        repo: RepoId,
        action: &RemoteAction,
    ) -> Result<Option<u32>, RemoteError> {
        action.check().map_err(|problem| match problem {
            Unsendable::Invalid => RemoteError::Invalid,
            Unsendable::Credential => RemoteError::Credential,
        })?;
        let (repo, token) = self.open(ctx, repo).await?;
        if self.label_locked(ctx, &repo).await? {
            return Err(RemoteError::LabelLocked);
        }
        if let Some((number, seen)) = action.expected_head() {
            let pull = self
                .github
                .pull_now(&repo, number, &token)
                .await
                .map_err(gone)?;
            let moved = matches!(action, RemoteAction::Merge { base, .. } if *base != pull.base);
            if moved || !pull.head.eq_ignore_ascii_case(seen) {
                return Err(RemoteError::HeadMoved);
            }
            let allowed = match action {
                RemoteAction::Merge { .. } => pull.can_merge(),
                _ => pull.state == PullState::Open,
            };
            if !allowed {
                return Err(RemoteError::NotReady);
            }
        }
        if let RemoteAction::Create { head, commit, .. } = action {
            let now = self
                .github
                .branch_now(&repo, head, &token)
                .await
                .map_err(gone)?;
            if !now.eq_ignore_ascii_case(commit) {
                return Err(RemoteError::HeadMoved);
            }
        }
        // Primero se apunta, como «sin confirmar»: si la aplicación se cierra a medias, queda dicho.
        let id = self
            .journal
            .begin(ActionEntry {
                id: 0,
                at: self.clock.now(),
                owner: repo.owner.clone(),
                repo: repo.name.clone(),
                kind: action.kind(),
                target: action.target(),
                outcome: ActionOutcome::Uncertain,
            })
            .map_err(|_| RemoteError::NotRecorded)?;
        let sent = self.github.act(&repo, action, &token).await;
        let outcome = match sent {
            Ok(_) => ActionOutcome::Done,
            Err(WriteError::Uncertain) => ActionOutcome::Uncertain,
            // Sin conexión o con las peticiones agotadas, GitHub no llegó a mirarla.
            Err(WriteError::Fetch(FetchError::Failed(
                SyncError::Network | SyncError::RateLimited,
            ))) => ActionOutcome::NotSent,
            Err(_) => ActionOutcome::Refused,
        };
        let created = sent.ok().flatten();
        // Ya está hecho o rechazado: no poder anotarlo no cambia el resultado.
        let _recorded = self.journal.finish(id, outcome, created.map(u64::from));
        sent.map_err(Into::into)
    }

    /// Lo hecho desde aquí, lo último primero. Lo excluido no se enseña.
    ///
    /// # Errors
    ///
    /// Si no se puede leer el registro o la configuración.
    pub async fn history(&self, ctx: &Context) -> Result<Vec<ActionEntry>, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let mut entries = self.journal.entries()?;
        entries.retain(|entry| !rules.is_excluded(&entry.owner, &entry.repo));
        entries.reverse();
        Ok(entries)
    }
}

/// Un mismo token clásico para varios propietarios, sin volver a pegarlo.
pub struct ReuseToken<'a, I, S, D, C> {
    pub connect: ConnectAccount<'a, I, S, D, C>,
}

impl<I, S, D, C> ReuseToken<'_, I, S, D, C>
where
    I: IdentityProvider,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    async fn token(&self, ctx: &Context, account: AccountId) -> Result<SecretString, AppError> {
        let accounts =
            scope::accounts(self.connect.data, &ctx.clone().for_account(account)).await?;
        let account = accounts.first().ok_or(AppError::AccountNotFound)?;
        scope::token(self.connect.secrets, ctx, account).await
    }

    /// Los propietarios a los que llega el token de una cuenta y que aún no están conectados.
    ///
    /// # Errors
    ///
    /// Si la cuenta no existe, no hay token o falla la petición.
    pub async fn candidates(
        &self,
        ctx: &Context,
        account: AccountId,
    ) -> Result<Vec<String>, AppError> {
        let token = self.token(ctx, account).await?;
        let mut owners = self.connect.identity.owners(&token).await?;
        let rules = self.connect.config.label_rules(ctx).await?;
        let connected = self.connect.data.accounts(ctx).await?;
        owners.retain(|owner| {
            !rules.is_owner_excluded(owner)
                && !connected
                    .iter()
                    .any(|known| known.owner.eq_ignore_ascii_case(owner))
        });
        owners.sort_by_key(|owner| owner.to_ascii_lowercase());
        Ok(owners)
    }

    /// Conecta otro propietario con el token de una cuenta ya conectada.
    ///
    /// # Errors
    ///
    /// Los de [`ConnectAccount::execute`].
    pub async fn execute(
        &self,
        ctx: &Context,
        account: AccountId,
        owner: &str,
    ) -> Result<ConnectedAccount, AppError> {
        let token = self.token(ctx, account).await?;
        self.connect.execute(ctx, owner, token).await
    }
}
