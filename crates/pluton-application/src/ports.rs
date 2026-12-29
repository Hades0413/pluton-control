//! Puertos: lo que los casos de uso necesitan del exterior.
//!
//! Se usan con genéricos (despacho estático); los adaptadores pueden implementarlos con `async fn`. Toda E/S externa de
//! un adaptador debe tener tiempo límite. Los errores son enumeraciones cerradas para que nunca lleven un token.

use std::future::Future;

use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::Alert;
use pluton_domain::ci::{Job, Run};
use pluton_domain::deployment::Deployment;
use pluton_domain::detail::{
    DependencyAlertDetail, PullRequestDetail, SecretAlertDetail, SecretCode,
};
use pluton_domain::id::{AccountId, JobId, RepoId, RunId};
use pluton_domain::labels::LabelRules;
use pluton_domain::log::LogTail;
use pluton_domain::notice::NoticeMemory;
use pluton_domain::preferences::Preferences;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::{Release, UpdateRecord};
use pluton_domain::repo::Repo;
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use pluton_domain::triage::Triage;
use secrecy::SecretString;

use crate::context::Context;

/// Por qué una fuente remota no entregó datos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FetchError {
    #[error("the token has no permission for this data")]
    NoPermission,
    #[error("the feature does not exist or is disabled")]
    Unavailable,
    #[error("the request failed: {0:?}")]
    Failed(SyncError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("the keyring is locked")]
    Locked,
    #[error("the keyring is not available")]
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the local data store failed")]
pub struct DataError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the configuration could not be read")]
pub struct ConfigError;

/// Lo que GitHub dice de un token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: AccountId,
    pub owner: String,
    pub owner_type: OwnerType,
    pub expires_at: Option<Timestamp>,
    pub access: AccessState,
}

pub trait IdentityProvider: Send + Sync {
    /// Valida un token para un propietario.
    fn identify(
        &self,
        owner: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<Identity, FetchError>> + Send;

    /// Datos que el token puede leer. Cuesta varias peticiones: solo se pide al conectar la cuenta, no en cada
    /// sincronización. No pide nada de un repositorio que `rules` excluya; si no queda ninguno que consultar, solo se
    /// da por legible la lista de repositorios.
    fn readable(
        &self,
        identity: &Identity,
        token: &SecretString,
        rules: &LabelRules,
    ) -> impl Future<Output = Result<Vec<Resource>, FetchError>> + Send;
}

pub trait RepoSource: Send + Sync {
    fn repos(
        &self,
        account: &Account,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Repo>, FetchError>> + Send;
}

pub trait AlertSource: Send + Sync {
    fn dependabot_alerts(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Alert>, FetchError>> + Send;

    /// El adaptador nunca debe pedir ni devolver el valor del secreto.
    fn secret_alerts(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Alert>, FetchError>> + Send;
}

pub trait PullRequestSource: Send + Sync {
    fn open_pull_requests(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<PullRequest>, FetchError>> + Send;
}

pub trait CiSource: Send + Sync {
    /// Ejecuciones recientes, con historial suficiente para estimar duraciones. Si hay más de las que caben en una
    /// consulta, también las recientes de la rama principal: una CI rota allí no puede quedar fuera.
    fn runs(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Run>, FetchError>> + Send;

    fn jobs(
        &self,
        repo: &Repo,
        run: RunId,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Job>, FetchError>> + Send;

    /// El final del registro de un paso. Solo existe para pasos terminados; si no, «no disponible».
    fn step_log(
        &self,
        repo: &Repo,
        job: JobId,
        step: u32,
        token: &SecretString,
    ) -> impl Future<Output = Result<LogTail, FetchError>> + Send;

    /// El final del registro de un trabajo entero. Solo existe cuando el trabajo ha terminado.
    fn job_log(
        &self,
        repo: &Repo,
        job: JobId,
        token: &SecretString,
    ) -> impl Future<Output = Result<LogTail, FetchError>> + Send;
}

pub trait DeploymentSource: Send + Sync {
    fn deployments(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Deployment>, FetchError>> + Send;
}

/// El detalle de un elemento, bajo demanda. El adaptador puede contestar con lo que pidió hace un momento. «No
/// disponible» es que ya no existe.
pub trait DetailSource: Send + Sync {
    fn dependency_alert(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> impl Future<Output = Result<DependencyAlertDetail, FetchError>> + Send;

    /// El adaptador nunca debe pedir ni devolver el valor del secreto. El contenido de los archivos solo sale por
    /// [`Self::secret_code`].
    fn secret_alert(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> impl Future<Output = Result<SecretAlertDetail, FetchError>> + Send;

    /// El fragmento del archivo de la ubicación número `location` (como en [`Self::secret_alert`]), **ya tapado**.
    /// `expand` pide tramos de contexto de más.
    ///
    /// El adaptador nunca debe devolver, registrar ni guardar el texto sin tapar. Si no puede tapar con seguridad,
    /// no hay fragmento.
    fn secret_code(
        &self,
        repo: &Repo,
        number: u32,
        location: u32,
        expand: u32,
        token: &SecretString,
    ) -> impl Future<Output = Result<SecretCode, FetchError>> + Send;

    fn pull_request(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> impl Future<Output = Result<PullRequestDetail, FetchError>> + Send;
}

/// La última versión publicada de la aplicación, sin ningún token.
pub trait ReleaseSource: Send + Sync {
    /// `None` si no hay ninguna publicada. Borradores y preliminares no cuentan.
    fn latest_release(&self) -> impl Future<Output = Result<Option<Release>, FetchError>> + Send;
}

/// Lo que se sabe de las versiones publicadas.
pub trait UpdateStore: Send + Sync {
    fn update_record(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Option<UpdateRecord>, DataError>> + Send;

    fn save_update_record(
        &self,
        ctx: &Context,
        record: &UpdateRecord,
    ) -> impl Future<Output = Result<(), DataError>> + Send;
}

/// Llavero del sistema. Cada token se identifica por su propietario.
///
/// Un adaptador no reintenta ni pide desbloquear en bucle: devuelve [`SecretError::Locked`].
pub trait SecretStore: Send + Sync {
    fn token(
        &self,
        ctx: &Context,
        owner: &str,
    ) -> impl Future<Output = Result<Option<SecretString>, SecretError>> + Send;

    fn set_token(
        &self,
        ctx: &Context,
        owner: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<(), SecretError>> + Send;

    /// Borrar lo que no existe no es un error.
    fn delete_token(
        &self,
        ctx: &Context,
        owner: &str,
    ) -> impl Future<Output = Result<(), SecretError>> + Send;
}

/// Datos que se piden repositorio a repositorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RepoResource {
    DependabotAlerts,
    SecretAlerts,
    PullRequests,
    Runs,
    Deployments,
}

impl RepoResource {
    pub const ALL: [Self; 5] = [
        Self::DependabotAlerts,
        Self::SecretAlerts,
        Self::PullRequests,
        Self::Runs,
        Self::Deployments,
    ];
}

impl From<RepoResource> for Resource {
    fn from(resource: RepoResource) -> Self {
        match resource {
            RepoResource::DependabotAlerts => Self::DependabotAlerts,
            RepoResource::SecretAlerts => Self::SecretAlerts,
            RepoResource::PullRequests => Self::PullRequests,
            RepoResource::Runs => Self::Runs,
            RepoResource::Deployments => Self::Deployments,
        }
    }
}

/// Lo que se sabe de un dato de un repositorio. Si no hay registro, aún no se ha consultado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoDataState {
    Synced,
    NoPermission,
    Unavailable,
}

/// Cambio de un dato de un repositorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoUpdate {
    /// Las variantes con datos sustituyen los de su clase y la dejan en [`RepoDataState::Synced`].
    DependabotAlerts(Vec<Alert>),
    SecretAlerts(Vec<Alert>),
    PullRequests(Vec<PullRequest>),
    Runs(Vec<Run>),
    Deployments(Vec<Deployment>),
    /// Conserva los datos anteriores.
    NoPermission(RepoResource),
    /// Borra los datos: la función no existe en el repositorio.
    Unavailable(RepoResource),
}

/// Un dato de un repositorio en la caché.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepoDataStatus {
    pub repo: RepoId,
    pub resource: RepoResource,
    pub state: RepoDataState,
    /// Última vez que la fuente confirmó el dato. «Sin permiso» conserva la anterior.
    pub updated_at: Option<Timestamp>,
}

/// Un dato de un repositorio cuyo último intento falló, o que quedó sin pedir porque la pasada se interrumpió.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepoFailure {
    pub repo: RepoId,
    pub resource: RepoResource,
    pub failure: SyncFailure,
}

/// Resumen de las ejecuciones en caché de un repositorio, para decidir cada cuánto se consulta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunActivity {
    pub repo: RepoId,
    /// Alguna ejecución en cola o en marcha. Las que esperan aprobación no cuentan: pueden tardar semanas.
    pub running: bool,
    pub latest_start: Option<Timestamp>,
}

/// Trabajos en caché de una ejecución.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CachedJobs {
    pub jobs: Vec<Job>,
    pub updated_at: Option<Timestamp>,
}

/// Caché local. Es el único sitio donde se guardan datos y nunca recibe tokens ni registros de CI.
pub trait DataRepository: Send + Sync {
    fn accounts(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Account>, DataError>> + Send;

    /// Crea o sustituye la cuenta con ese identificador.
    fn save_account(
        &self,
        ctx: &Context,
        account: &Account,
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    /// Actualiza una cuenta que ya existe; si no existe no hace nada. Así una pasada en curso no resucita una cuenta
    /// recién desconectada.
    fn update_account(
        &self,
        ctx: &Context,
        account: &Account,
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    /// Borra la cuenta y toda su caché: repositorios, sus datos y el estado de sincronización.
    fn delete_account(
        &self,
        ctx: &Context,
        account: AccountId,
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    fn repos(&self, ctx: &Context) -> impl Future<Output = Result<Vec<Repo>, DataError>> + Send;

    /// Deja exactamente estos repositorios en la cuenta; de los que desaparecen se borra todo. Sin la cuenta no hace
    /// nada.
    fn replace_repos(
        &self,
        ctx: &Context,
        account: AccountId,
        repos: &[Repo],
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    /// Sin el repositorio en la caché no hace nada. `at` queda como fecha del dato, salvo con «sin permiso». Salvo
    /// en ese caso, el fallo pendiente del dato queda resuelto en la misma operación.
    fn save_repo_data(
        &self,
        ctx: &Context,
        repo: RepoId,
        update: RepoUpdate,
        at: Timestamp,
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    fn repo_data_states(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<RepoDataStatus>, DataError>> + Send;

    fn repo_failures(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<RepoFailure>, DataError>> + Send;

    /// Anota el mismo fallo en todos esos datos, de una vez. Los de repositorios que no están en la caché se ignoran.
    fn save_repo_failures(
        &self,
        ctx: &Context,
        items: &[(RepoId, RepoResource)],
        failure: SyncFailure,
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    fn run_activity(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<RunActivity>, DataError>> + Send;

    fn alerts(&self, ctx: &Context) -> impl Future<Output = Result<Vec<Alert>, DataError>> + Send;

    fn pull_requests(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<PullRequest>, DataError>> + Send;

    fn runs(&self, ctx: &Context) -> impl Future<Output = Result<Vec<Run>, DataError>> + Send;

    /// Las ejecuciones en caché de un solo repositorio.
    fn repo_runs(
        &self,
        ctx: &Context,
        repo: RepoId,
    ) -> impl Future<Output = Result<Vec<Run>, DataError>> + Send;

    fn deployments(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Deployment>, DataError>> + Send;

    fn jobs(
        &self,
        ctx: &Context,
        run: RunId,
    ) -> impl Future<Output = Result<CachedJobs, DataError>> + Send;

    /// Sustituye los trabajos de una ejecución en caché; sin la ejecución no hace nada.
    fn save_jobs(
        &self,
        ctx: &Context,
        run: RunId,
        jobs: &[Job],
        at: Timestamp,
    ) -> impl Future<Output = Result<(), DataError>> + Send;

    fn sync_states(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<SyncState>, DataError>> + Send;

    /// Sin la cuenta no hace nada.
    fn save_sync_state(
        &self,
        ctx: &Context,
        state: SyncState,
    ) -> impl Future<Output = Result<(), DataError>> + Send;
}

/// Configuración del usuario: `labels.toml` y `config.toml`.
pub trait ConfigRepository: Send + Sync {
    fn label_rules(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<LabelRules, ConfigError>> + Send;

    /// Lo que no se entiende vale por defecto, así que un archivo roto no oculta a nadie.
    fn preferences(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Preferences, ConfigError>> + Send;
}

/// Lo que la persona ha decidido apartar. No es caché: no se puede volver a descargar.
pub trait TriageStore: Send + Sync {
    fn triage(&self, ctx: &Context) -> impl Future<Output = Result<Triage, DataError>> + Send;

    /// Lee, aplica `change` y guarda de una vez.
    fn update_triage<T: Send>(
        &self,
        ctx: &Context,
        change: impl FnOnce(&mut Triage) -> T + Send,
    ) -> impl Future<Output = Result<T, DataError>> + Send;
}

/// Lo ya visto para no repetir avisos.
pub trait NoticeStore: Send + Sync {
    fn notice_memory(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<NoticeMemory, DataError>> + Send;

    fn save_notice_memory(
        &self,
        ctx: &Context,
        memory: &NoticeMemory,
    ) -> impl Future<Output = Result<(), DataError>> + Send;
}

/// La hora actual.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}
