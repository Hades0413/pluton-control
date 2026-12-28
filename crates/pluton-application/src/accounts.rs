//! Alta y baja de cuentas.

use pluton_domain::account::Account;
use pluton_domain::sync::Resource;
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository, IdentityProvider, SecretStore};
use crate::scope;

/// Valida un token, lo guarda en el llavero y registra la cuenta. No depende de [`Context::account`].
pub struct ConnectAccount<'a, I, S, D, C> {
    pub identity: &'a I,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedAccount {
    pub account: Account,
    /// Datos que el token puede leer.
    pub readable: Vec<Resource>,
}

impl<I, S, D, C> ConnectAccount<'_, I, S, D, C>
where
    I: IdentityProvider,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    /// Conectar otra vez el mismo propietario sustituye su token.
    ///
    /// # Errors
    ///
    /// Si el propietario está excluido, el token no vale, o fallan el llavero o la caché.
    pub async fn execute(
        &self,
        ctx: &Context,
        owner: &str,
        token: SecretString,
    ) -> Result<ConnectedAccount, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        if rules.is_owner_excluded(owner) {
            return Err(AppError::OwnerExcluded);
        }
        let identity = self.identity.identify(owner, &token).await?;
        if rules.is_owner_excluded(&identity.owner) {
            return Err(AppError::OwnerExcluded);
        }
        let readable = self.identity.readable(&identity, &token, &rules).await?;
        let account = Account {
            id: identity.id,
            owner: identity.owner,
            owner_type: identity.owner_type,
            expires_at: identity.expires_at,
            access: identity.access,
        };
        let existed = self
            .data
            .accounts(ctx)
            .await?
            .iter()
            .any(|known| known.id == account.id);

        self.secrets.set_token(ctx, &account.owner, &token).await?;
        if let Err(error) = self.data.save_account(ctx, &account).await {
            // Una cuenta nueva sin registro dejaría un token huérfano; se informa el error original.
            if !existed && let Err(cleanup) = self.secrets.delete_token(ctx, &account.owner).await {
                return Err(cleanup.into());
            }
            return Err(error.into());
        }
        Ok(ConnectedAccount { account, readable })
    }
}

/// Borra el token y la caché de la cuenta del contexto.
pub struct DisconnectAccount<'a, S, D> {
    pub secrets: &'a S,
    pub data: &'a D,
}

impl<S: SecretStore, D: DataRepository> DisconnectAccount<'_, S, D> {
    /// Primero el token: si el llavero falla no se borra nada y se puede repetir.
    ///
    /// # Errors
    ///
    /// Sin cuenta en el contexto, con una desconocida, o si fallan el llavero o la caché.
    pub async fn execute(&self, ctx: &Context) -> Result<(), AppError> {
        if ctx.account.is_none() {
            return Err(AppError::AccountRequired);
        }
        for account in scope::accounts(self.data, ctx).await? {
            self.secrets.delete_token(ctx, &account.owner).await?;
            self.data.delete_account(ctx, account.id).await?;
        }
        Ok(())
    }
}

/// Las cuentas conectadas, ordenadas por propietario. Solo lee la caché: ni red ni llavero.
pub struct ListAccounts<'a, D> {
    pub data: &'a D,
}

impl<D: DataRepository> ListAccounts<'_, D> {
    /// # Errors
    ///
    /// Si falla la caché o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context) -> Result<Vec<Account>, AppError> {
        let mut accounts = scope::accounts(self.data, ctx).await?;
        accounts.sort_by_key(|account| account.owner.to_ascii_lowercase());
        Ok(accounts)
    }
}
