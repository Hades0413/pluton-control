//! El detalle de una alerta o de un PR, bajo demanda. Nunca pasa por la caché de disco.

use pluton_domain::detail::{
    DependencyAlertDetail, PullRequestDetail, SecretAlertDetail, SecretCode,
};
use pluton_domain::id::RepoId;
use pluton_domain::pull_request::{CommitCi, commit_ci};
use pluton_domain::repo::Repo;
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, DataRepository, DetailSource, FetchError, SecretStore};
use crate::scope;

/// Todos solo atienden a repositorios visibles: ni excluidos ni de un propietario oculto.
pub struct GetDetail<'a, G, S, D, C> {
    pub github: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
}

/// «No disponible» en un detalle es que ya no existe.
fn gone(error: FetchError) -> AppError {
    match error {
        FetchError::Unavailable => AppError::NotFound,
        other => other.into(),
    }
}

impl<G, S, D, C> GetDetail<'_, G, S, D, C>
where
    G: DetailSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
{
    async fn open(&self, ctx: &Context, repo: RepoId) -> Result<(Repo, SecretString), AppError> {
        let (repo, account) = scope::repo(self.data, self.config, ctx, repo).await?;
        let token = scope::token(self.secrets, ctx, &account).await?;
        Ok((repo, token))
    }

    /// # Errors
    ///
    /// Si el repositorio no es visible, no hay token o falla la petición.
    pub async fn dependency_alert(
        &self,
        ctx: &Context,
        repo: RepoId,
        number: u32,
    ) -> Result<(Repo, DependencyAlertDetail), AppError> {
        let (repo, token) = self.open(ctx, repo).await?;
        let detail = self
            .github
            .dependency_alert(&repo, number, &token)
            .await
            .map_err(gone)?;
        Ok((repo, detail))
    }

    /// # Errors
    ///
    /// Los de [`Self::dependency_alert`].
    pub async fn secret_alert(
        &self,
        ctx: &Context,
        repo: RepoId,
        number: u32,
    ) -> Result<(Repo, SecretAlertDetail), AppError> {
        let (repo, token) = self.open(ctx, repo).await?;
        let detail = self
            .github
            .secret_alert(&repo, number, &token)
            .await
            .map_err(gone)?;
        Ok((repo, detail))
    }

    /// El código de una ubicación del secreto, ya tapado. Aparte del detalle para que este no espere.
    ///
    /// # Errors
    ///
    /// Los de [`Self::dependency_alert`].
    pub async fn secret_code(
        &self,
        ctx: &Context,
        repo: RepoId,
        number: u32,
        location: u32,
        expand: u32,
    ) -> Result<SecretCode, AppError> {
        let (repo, token) = self.open(ctx, repo).await?;
        self.github
            .secret_code(&repo, number, location, expand, &token)
            .await
            .map_err(gone)
    }

    /// El PR con el estado de la CI de su último commit según la caché de ejecuciones.
    ///
    /// # Errors
    ///
    /// Los de [`Self::dependency_alert`].
    pub async fn pull_request(
        &self,
        ctx: &Context,
        repo: RepoId,
        number: u32,
    ) -> Result<(Repo, PullRequestDetail, CommitCi), AppError> {
        let (repo, token) = self.open(ctx, repo).await?;
        let detail = self
            .github
            .pull_request(&repo, number, &token)
            .await
            .map_err(gone)?;
        let runs = self.data.repo_runs(ctx, repo.id).await?;
        let ci = commit_ci(repo.id, &detail.head_sha, &runs);
        Ok((repo, detail, ci))
    }
}
