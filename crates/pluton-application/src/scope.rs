//! Qué cuentas y repositorios entran en una petición. Lo excluido nunca entra.

use pluton_domain::account::Account;
use pluton_domain::id::RepoId;
use pluton_domain::labels::LabelRules;
use pluton_domain::repo::Repo;
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{DataRepository, SecretStore};

/// Las cuentas del contexto, incluidas las de propietarios excluidos.
pub(crate) async fn accounts<D: DataRepository>(
    data: &D,
    ctx: &Context,
) -> Result<Vec<Account>, AppError> {
    let mut accounts = data.accounts(ctx).await?;
    if let Some(wanted) = ctx.account {
        accounts.retain(|account| account.id == wanted);
        if accounts.is_empty() {
            return Err(AppError::AccountNotFound);
        }
    }
    Ok(accounts)
}

/// Los repositorios en caché de estas cuentas, sin los excluidos.
pub(crate) async fn repos<D: DataRepository>(
    data: &D,
    ctx: &Context,
    accounts: &[Account],
    rules: &LabelRules,
) -> Result<Vec<Repo>, AppError> {
    let mut repos = data.repos(ctx).await?;
    repos.retain(|repo| {
        accounts.iter().any(|account| account.id == repo.account_id)
            && !rules.is_excluded(&repo.owner, &repo.name)
    });
    Ok(repos)
}

/// Un repositorio visible y la cuenta a la que pertenece.
pub(crate) async fn repo<D: DataRepository>(
    data: &D,
    ctx: &Context,
    rules: &LabelRules,
    id: RepoId,
) -> Result<(Repo, Account), AppError> {
    let accounts = accounts(data, ctx).await?;
    let repo = repos(data, ctx, &accounts, rules)
        .await?
        .into_iter()
        .find(|repo| repo.id == id)
        .ok_or(AppError::NotFound)?;
    let account = accounts
        .into_iter()
        .find(|account| account.id == repo.account_id)
        .ok_or(AppError::NotFound)?;
    Ok((repo, account))
}

/// Una sola lectura del llavero, sin reintentos.
pub(crate) async fn token<S: SecretStore>(
    secrets: &S,
    ctx: &Context,
    account: &Account,
) -> Result<SecretString, AppError> {
    secrets
        .token(ctx, &account.owner)
        .await?
        .ok_or(AppError::MissingToken)
}
