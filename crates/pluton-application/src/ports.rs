//! Puertos: lo que los casos de uso necesitan del exterior.
//!
//! Se usan con genéricos (despacho estático); los adaptadores pueden implementarlos con `async fn`. Toda E/S externa de
//! un adaptador debe tener tiempo límite. Los errores son enumeraciones cerradas para que nunca lleven un token.

use std::collections::BTreeSet;
use std::future::Future;
use std::time::Duration;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::install::InstallError;
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::ai::{AiModel, AiPrompt, AiState, AiStop, AiUsage, Endpoint};
use pluton_domain::alert::Alert;
use pluton_domain::audit::{AuditFacts, Contents, Protection, RuleSettings};
use pluton_domain::ci::{Job, Run};
use pluton_domain::commit::CommitDetail;
use pluton_domain::deployment::Deployment;
use pluton_domain::detail::{
    DependencyAlertDetail, PullRequestDetail, SecretAlertDetail, SecretCode,
};
use pluton_domain::expiry::Expiration;
use pluton_domain::git::extra::{CommitHelp, ImagePair, ImageSource, PullPreview};
use pluton_domain::git::lockfiles::Declared;
use pluton_domain::git::review::{Advisory, Package as Dependency, Review, ReviewScope};
use pluton_domain::git::{
    Area, Blame, CodeSearch, Compare, ConflictFile, FileDiff, Found, GitAction, GitResult, History,
    LocalCommitDetail, LostCommits, MergePreview, RebasePlan, RepoState, RepoSummary, Rewind,
    StoredRepo,
};
use pluton_domain::graph::{BranchList, Commit};
use pluton_domain::id::{AccountId, JobId, RepoId, RunId};
use pluton_domain::insight::{Annotation, HistoryRun, RunInfo, WorkflowSource};
use pluton_domain::labels::LabelRules;
use pluton_domain::log::LogTail;
use pluton_domain::note::{MarksDamaged, NoteState};
use pluton_domain::notice::NoticeMemory;
use pluton_domain::pc::PcStatus;
use pluton_domain::preferences::Preferences;
use pluton_domain::profile::RepoProfile;
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::Package;
use pluton_domain::release::{Release, UpdateRecord};
use pluton_domain::remote::{ActionEntry, ActionOutcome, PullNow, RemoteAction, RemotePowers};
use pluton_domain::repo::Repo;
use pluton_domain::sync::{Resource, SyncError, SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use pluton_domain::trend::Snapshot;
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

    /// A qué propietarios llega un mismo token: quien lo creó y sus organizaciones. Vacío si el token es de un solo
    /// propietario (los *fine-grained* y los de la GitHub App).
    fn owners(
        &self,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<String>, FetchError>> + Send;
}

/// Por qué no salió una escritura en GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    /// No llegó a salir, o GitHub la rechazó por algo que no es de la acción (token, límite…).
    #[error(transparent)]
    Fetch(#[from] FetchError),
    /// Se envió y no se sabe si se hizo. No se repite: podría hacerse dos veces.
    #[error("the action was sent but its result is unknown")]
    Uncertain,
    /// GitHub dice que no se puede fusionar.
    #[error("the pull request cannot be merged")]
    NotMergeable,
    #[error("the branch has moved")]
    HeadMoved,
    /// No se puede aprobar ni pedir cambios en un PR propio.
    #[error("the pull request is your own")]
    OwnPull,
    #[error("there is already a pull request for that branch")]
    AlreadyExists,
    #[error("there is nothing to merge between those branches")]
    NothingToMerge,
    /// La ejecución ya terminó, sigue en marcha o es demasiado antigua.
    #[error("the run does not admit that now")]
    RunState,
    #[error("GitHub rejected the action")]
    Rejected,
}

/// Lo único que escribe en GitHub, y solo lo que cabe en [`RemoteAction`].
pub trait RemoteWriter: Send + Sync {
    fn powers(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<RemotePowers, FetchError>> + Send;

    /// El PR tal como está ahora: nunca de la caché.
    fn pull_now(
        &self,
        repo: &Repo,
        number: u32,
        token: &SecretString,
    ) -> impl Future<Output = Result<PullNow, FetchError>> + Send;

    /// El último commit de una rama tal como está ahora: nunca de la caché.
    fn branch_now(
        &self,
        repo: &Repo,
        branch: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<String, FetchError>> + Send;

    /// Lo envía una sola vez. Devuelve el número del PR creado.
    fn act(
        &self,
        repo: &Repo,
        action: &RemoteAction,
        token: &SecretString,
    ) -> impl Future<Output = Result<Option<u32>, WriteError>> + Send;
}

/// El registro local de lo hecho en GitHub.
pub trait RemoteJournal: Send + Sync {
    /// Apunta una acción a punto de enviarse y devuelve su número. `entry.id` no cuenta.
    ///
    /// # Errors
    ///
    /// Si no se puede guardar.
    fn begin(&self, entry: ActionEntry) -> Result<u64, DataError>;

    /// Cómo acabó y, si no lo tenía, sobre qué número.
    ///
    /// # Errors
    ///
    /// Si no se puede guardar.
    fn finish(&self, id: u64, outcome: ActionOutcome, target: Option<u64>)
    -> Result<(), DataError>;

    /// De la más antigua a la más reciente.
    ///
    /// # Errors
    ///
    /// Si no se puede leer.
    fn entries(&self) -> Result<Vec<ActionEntry>, DataError>;
}

pub trait RepoSource: Send + Sync {
    fn repos(
        &self,
        account: &Account,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Repo>, FetchError>> + Send;
}

/// Una instalación de la GitHub App: en qué propietario y con qué alcance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInstallation {
    pub owner: String,
    pub owner_type: OwnerType,
    /// Todos sus repositorios, o solo los elegidos.
    pub all_repositories: bool,
    pub suspended: bool,
}

pub trait InstallationSource: Send + Sync {
    /// Solo con la sesión de la aplicación.
    fn installations(
        &self,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<AppInstallation>, FetchError>> + Send;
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

/// Lo que se lee solo al abrir una ejecución, un commit, la ficha de un repositorio o el grafo de ramas. Todos los textos de terceros salen **ya tapados**
/// (salvo los nombres de rama, que sirven para emparejar). Nada se guarda en disco.
pub trait InsightSource: Send + Sync {
    fn run_info(
        &self,
        repo: &Repo,
        run: RunId,
        token: &SecretString,
    ) -> impl Future<Output = Result<RunInfo, FetchError>> + Send;

    /// Los avisos de un trabajo. Requiere el permiso «Checks».
    fn annotations(
        &self,
        repo: &Repo,
        job: JobId,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Annotation>, FetchError>> + Send;

    /// Un archivo de flujo en un commit. Que no se pueda enseñar no es un error.
    fn workflow(
        &self,
        repo: &Repo,
        path: &str,
        commit: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<WorkflowSource, FetchError>> + Send;

    /// Las últimas ejecuciones de un flujo en una rama (en todas, si va vacía).
    fn flow_runs(
        &self,
        repo: &Repo,
        workflow: u64,
        branch: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<HistoryRun>, FetchError>> + Send;

    /// Las etiquetas, sin tapar: `(nombre, commit)`.
    fn tags(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<(String, String)>, FetchError>> + Send;

    /// Un commit con sus archivos y diferencias ya tapadas. `sha` es un identificador completo.
    fn commit_detail(
        &self,
        repo: &Repo,
        sha: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<CommitDetail, FetchError>> + Send;

    /// La ficha del repositorio. Solo falla si no se puede leer el repositorio en sí.
    fn repo_profile(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<RepoProfile, FetchError>> + Send;

    fn branches(
        &self,
        repo: &Repo,
        token: &SecretString,
    ) -> impl Future<Output = Result<BranchList, FetchError>> + Send;

    /// Los últimos commits desde `from` (un commit o una rama). Un repositorio vacío es «no disponible».
    fn commits(
        &self,
        repo: &Repo,
        from: &str,
        token: &SecretString,
    ) -> impl Future<Output = Result<Vec<Commit>, FetchError>> + Send;
}

/// La última versión publicada de la aplicación, sin ningún token.
pub trait ReleaseSource: Send + Sync {
    /// `None` si no hay ninguna publicada. Borradores y preliminares no cuentan.
    fn latest_release(&self) -> impl Future<Output = Result<Option<Release>, FetchError>> + Send;
}

/// Los archivos de una publicación de la propia aplicación. Sin token.
pub trait PackageSource: Send + Sync {
    /// Lo publicado como `name` en la versión; `None` si no está.
    fn package(
        &self,
        version: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<Package>, FetchError>> + Send;

    /// El `SHA256SUMS` de la versión.
    fn sums(&self, version: &str) -> impl Future<Output = Result<String, FetchError>> + Send;

    /// Entrega el archivo por trozos, sin pasar de `max` bytes. Si `sink` devuelve `false`, se deja de pedir.
    fn download(
        &self,
        version: &str,
        name: &str,
        max: u64,
        sink: impl FnMut(&[u8]) -> bool + Send,
    ) -> impl Future<Output = Result<(), FetchError>> + Send;
}

/// El paquete no se pudo escribir o leer; el adaptador ya lo ha registrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the package could not be written or read")]
pub struct VaultError;

/// Un paquete a medio escribir. Al soltarlo sin terminar, se borra.
pub trait PackageWriter: Send {
    /// # Errors
    ///
    /// Si no se puede escribir.
    fn write(&mut self, chunk: &[u8]) -> Result<(), VaultError>;

    /// Si la suma es `expected`, lo deja con su nombre y devuelve dónde.
    ///
    /// # Errors
    ///
    /// [`InstallError::Unverified`] o [`InstallError::NotSaved`].
    fn finish(self, expected: &str) -> Result<PathBuf, InstallError>;
}

/// Dónde se guardan los paquetes descargados y qué se sabe de esta instalación.
pub trait PackageVault: Send + Sync {
    type Writer: PackageWriter;

    /// La arquitectura del paquete que actualizaría esta instalación; `None` si no se instaló desde el `.deb`.
    fn arch(&self) -> Option<&'static str>;

    /// Empieza `name`, borrando lo descargado antes.
    ///
    /// # Errors
    ///
    /// Si no se puede crear.
    fn create(&self, name: &str) -> Result<Self::Writer, VaultError>;

    /// La suma de un archivo ya guardado.
    ///
    /// # Errors
    ///
    /// Si no es un archivo legible.
    fn sha256(&self, path: &Path) -> Result<String, VaultError>;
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

    /// Antes de salir: esperar, como mucho `limit`, a lo que se esté guardando por su cuenta.
    fn settle(&self, _limit: Duration) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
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

    /// Las que dicen cómo está algo ahora: las de la rama principal y las del último commit de un PR abierto. Leer
    /// todo el historial para eso es la mayor parte de lo que cuesta cada recálculo.
    fn deciding_runs(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Run>, DataError>> + Send;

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

/// Lo que el auditor lee de un repositorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditReading {
    pub contents: Contents,
    pub protection: Protection,
}

pub trait AuditSource: Send + Sync {
    /// Los archivos y la protección de la rama principal. Con `known`, lo que no haya cambiado no se vuelve a
    /// descargar. La falta de permiso no es un error: queda dicho en la lectura.
    fn audit(
        &self,
        repo: &Repo,
        known: Option<&AuditFacts>,
        token: &SecretString,
    ) -> impl Future<Output = Result<AuditReading, FetchError>> + Send;
}

/// Caché de lo leído por el auditor. Se borra con su repositorio.
pub trait AuditStore: Send + Sync {
    fn audit_facts(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<(RepoId, AuditFacts)>, DataError>> + Send;

    /// Sin el repositorio en la caché no hace nada.
    fn save_audit_facts(
        &self,
        ctx: &Context,
        repo: RepoId,
        facts: &AuditFacts,
    ) -> impl Future<Output = Result<(), DataError>> + Send;
}

/// Lo que la persona ha elegido sobre el auditor y la limpieza.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planning {
    pub rules: RuleSettings,
    /// Repositorios que no se vuelven a proponer para archivar.
    pub kept: BTreeSet<RepoId>,
    /// Meses sin actividad para proponerlo.
    pub months: u16,
}

impl Default for Planning {
    fn default() -> Self {
        Self {
            rules: RuleSettings::default(),
            kept: BTreeSet::new(),
            months: pluton_domain::archive::DEFAULT_MONTHS,
        }
    }
}

pub trait PlanningStore: Send + Sync {
    fn planning(&self, ctx: &Context) -> impl Future<Output = Result<Planning, DataError>> + Send;

    fn update_planning<T: Send>(
        &self,
        ctx: &Context,
        change: impl FnOnce(&mut Planning) -> T + Send,
    ) -> impl Future<Output = Result<T, DataError>> + Send;
}

/// Las caducidades apuntadas. No son caché. Nunca llevan el valor de una clave.
pub trait ExpirationStore: Send + Sync {
    fn expirations(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Expiration>, DataError>> + Send;

    fn update_expirations<T: Send>(
        &self,
        ctx: &Context,
        change: impl FnOnce(&mut Vec<Expiration>) -> T + Send,
    ) -> impl Future<Output = Result<T, DataError>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CalendarFileError {
    /// La ruta no es absoluta, no acaba en `.ics`, su carpeta no existe o el destino no es un archivo corriente.
    #[error("the path cannot be used")]
    Path,
    #[error("the calendar could not be written")]
    Io,
}

/// Escribe el calendario donde la persona diga.
pub trait CalendarFiles: Send + Sync {
    /// Devuelve la ruta escrita.
    fn write(
        &self,
        path: &str,
        text: String,
    ) -> impl Future<Output = Result<String, CalendarFileError>> + Send;
}

/// Lo que la persona ha decidido apartar. No es caché: no se puede volver a descargar. Con las caducidades que apunta,
/// porque «Hoy» enseña las dos cosas.
pub trait TriageStore: ExpirationStore {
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

/// Por qué el proveedor de IA no respondió. Sin texto del servidor: podría repetir la clave o lo enviado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("the provider rejected the key")]
    KeyRejected,
    /// La clave vale, pero no permite esto.
    #[error("the provider does not allow this request")]
    Forbidden,
    /// Petición no admitida sin un código que diga por qué (demasiado larga, un parámetro, un límite de gasto…).
    #[error("the provider rejected the request")]
    Rejected,
    #[error("no credit left or rate limited")]
    Quota,
    #[error("the model does not exist or is not available to this key")]
    ModelNotFound,
    #[error("the request is too large for the model")]
    ContextTooLarge,
    /// No se llegó a conectar: no se envió nada.
    #[error("the provider could not be reached")]
    Unreachable,
    /// Se cortó o venció el tiempo con la petición ya enviada.
    #[error("the connection was lost")]
    Network,
    #[error("the provider failed")]
    Server,
    #[error("unexpected response")]
    InvalidResponse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderReply {
    pub stop: AiStop,
    pub usage: AiUsage,
    /// Lo generado, estimado aquí (texto y razonamiento), por si el proveedor no dice cuánto.
    pub generated: u64,
}

/// Un servicio de IA. Las implementaciones no siguen redirecciones y no registran la clave ni los cuerpos.
pub trait AiProvider: Send + Sync {
    /// El cuerpo exacto que se enviará para `prompt`: es lo que se enseña en la vista previa.
    fn request_body(&self, endpoint: &Endpoint, prompt: &AiPrompt) -> String;

    /// Envía `body` tal cual y entrega el texto según llega.
    fn stream(
        &self,
        endpoint: &Endpoint,
        key: Option<&SecretString>,
        body: &str,
        max_output_tokens: u32,
        sink: &mut (dyn FnMut(&str) + Send),
    ) -> impl Future<Output = Result<ProviderReply, ProviderError>> + Send;

    fn models(
        &self,
        endpoint: &Endpoint,
        key: Option<&SecretString>,
    ) -> impl Future<Output = Result<Vec<AiModel>, ProviderError>> + Send;
}

/// Lo gastado y lo decidido sobre el asistente. No es caché.
pub trait AiStore: Send + Sync {
    fn ai_state(&self, ctx: &Context) -> impl Future<Output = Result<AiState, DataError>> + Send;

    /// Lee, aplica `change` y guarda de una vez, también entre procesos.
    fn update_ai<T: Send>(
        &self,
        ctx: &Context,
        change: impl FnOnce(&mut AiState) -> T + Send,
    ) -> impl Future<Output = Result<T, DataError>> + Send;
}

/// Las fotos semanales de la nota.
pub trait NoteStore: Send + Sync {
    fn note_state(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<NoteState, DataError>> + Send;

    fn update_note<T: Send>(
        &self,
        ctx: &Context,
        change: impl FnOnce(&mut NoteState) -> T + Send,
    ) -> impl Future<Output = Result<T, DataError>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NoteFileError {
    /// La carpeta no existe o no es una carpeta.
    #[error("the folder is not available")]
    Folder,
    /// El archivo es un enlace simbólico, no es texto o es demasiado grande.
    #[error("the file cannot be written safely")]
    Unsafe,
    /// Faltan las marcas o están repetidas.
    #[error("the marks of the note are damaged")]
    Marks,
    #[error("the note could not be written")]
    Io,
}

/// Escribe la nota dentro de la carpeta elegida y en ningún otro sitio.
/// Lo que se hace con el texto que hubiera. Propio, para poder ejecutarse en otro hilo.
pub type NoteChange =
    Box<dyn Fn(Option<&str>) -> Result<String, MarksDamaged> + Send + Sync + 'static>;

pub trait NoteFiles: Send + Sync {
    /// Lee `name`, aplica `change` y lo sustituye de forma atómica. Devuelve la ruta escrita.
    fn rewrite(
        &self,
        folder: &str,
        name: &str,
        change: NoteChange,
    ) -> impl Future<Output = Result<String, NoteFileError>> + Send;
}

/// La evolución guardada. No es caché: no se puede volver a descargar.
pub trait TrendStore: Send + Sync {
    fn trends(
        &self,
        ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Snapshot>, DataError>> + Send;

    /// Lee, anota y guarda de una vez.
    fn record_trend(
        &self,
        ctx: &Context,
        snapshot: Snapshot,
    ) -> impl Future<Output = Result<(), DataError>> + Send;
}

/// Lo que se puede saber de este equipo sin privilegios y sin ejecutar nada. Nunca falla: lo ilegible queda vacío.
pub trait SystemProbe: Send + Sync {
    fn read(&self) -> impl Future<Output = PcStatus> + Send;
}

/// La hora actual.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;

    /// Segundos que la zona local lleva de adelanto sobre UTC en ese momento.
    fn utc_offset(&self, _at: Timestamp) -> i32 {
        0
    }
}

/// El `git` del equipo. Todo bloquea (procesos y disco): se llama desde un hilo propio. Las rutas son las de la lista y
/// lo que llega de la ventana ya está validado.
#[expect(
    clippy::missing_errors_doc,
    reason = "los errores son los tipos, ya descritos"
)]
pub trait GitWorkspace: Send + Sync {
    /// `None` si git no está instalado.
    fn version(&self) -> Option<String>;
    /// Un solo `git status`, sin ejecutar nada del repositorio.
    fn summary(&self, repo: &Path) -> RepoSummary;
    fn state(&self, repo: &Path) -> GitResult<RepoState>;
    /// `focused`: solo la rama actual, la suya del remoto y la principal.
    fn history(
        &self,
        repo: &Path,
        limit: u32,
        path: Option<&str>,
        focused: bool,
    ) -> GitResult<History>;
    fn commit(&self, repo: &Path, sha: &str) -> GitResult<LocalCommitDetail>;
    /// Sin `spaces` no se cuentan los cambios que solo son de espacios.
    fn diff(&self, repo: &Path, area: Area, path: &str, spaces: bool) -> GitResult<FileDiff>;
    fn blame(&self, repo: &Path, path: &str) -> GitResult<Blame>;
    /// Lo único que cambia algo. `cancel` corta la orden en marcha.
    fn act(&self, repo: &Path, action: &GitAction, cancel: &AtomicBool) -> GitResult<()>;
    /// Clona `url` en `target`, que no debe existir.
    fn clone_into(&self, url: &str, target: &Path, cancel: &AtomicBool) -> GitResult<()>;
    /// Los repositorios que hay dentro de una carpeta.
    fn find(&self, folder: &Path) -> Found;
    fn rebase_plan(&self, repo: &Path, base: &str) -> GitResult<RebasePlan>;
    fn conflict(&self, repo: &Path, path: &str) -> GitResult<ConflictFile>;
    /// Sin tocar nada del repositorio.
    fn preview_merge(&self, repo: &Path, branch: &str) -> GitResult<MergePreview>;
    /// `to` en `None`: la carpeta de trabajo.
    fn compare(
        &self,
        repo: &Path,
        from: &str,
        to: Option<&str>,
        spaces: bool,
    ) -> GitResult<Compare>;
    fn commit_help(&self, repo: &Path) -> GitResult<CommitHelp>;
    /// Cómo quedaría pedir que la rama actual se fusione en `base`.
    fn pull_preview(&self, repo: &Path, base: &str) -> GitResult<PullPreview>;
    fn images(
        &self,
        repo: &Path,
        source: &ImageSource,
        path: &str,
        previous: Option<&str>,
    ) -> GitResult<ImagePair>;
    /// Un repositorio vacío en `target`, que no debe existir.
    fn init(&self, target: &Path, cancel: &AtomicBool) -> GitResult<()>;
    fn lost_commits(&self, repo: &Path) -> GitResult<LostCommits>;
    /// Los commits que añadieron o quitaron ese texto.
    fn search_code(&self, repo: &Path, text: &str) -> GitResult<CodeSearch>;
    /// Guarda el commit como parche en `folder`, sin pisar nada. Devuelve el nombre del archivo.
    fn save_patch(&self, repo: &Path, sha: &str, folder: &Path) -> GitResult<String>;
    /// Pone los cambios del parche en la carpeta de trabajo: entero o nada.
    fn apply_patch(&self, repo: &Path, file: &Path, cancel: &AtomicBool) -> GitResult<()>;
    /// Crea en `parent` otra carpeta de trabajo con esa rama.
    fn add_worktree(
        &self,
        repo: &Path,
        branch: &str,
        parent: &Path,
        cancel: &AtomicBool,
    ) -> GitResult<()>;
    /// La carpeta de una de las otras carpetas de trabajo, comprobada.
    fn worktree_folder(&self, repo: &Path, id: &str) -> GitResult<PathBuf>;
    /// Deshacer o rehacer, comprobando que todo sigue como se esperaba.
    fn rewind(&self, repo: &Path, rewind: &Rewind, cancel: &AtomicBool) -> GitResult<()>;
    /// La revisión de seguridad, sin red y sin ejecutar nada del repositorio. Nunca lleva credenciales.
    fn review(&self, repo: &Path, scope: ReviewScope) -> GitResult<Review>;
    /// Los paquetes públicos de sus archivos de versiones.
    fn packages(&self, repo: &Path) -> GitResult<Declared>;
}

/// Lo que ha contestado la base de avisos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Advisories {
    pub list: Vec<Advisory>,
    /// Paquetes por los que se ha preguntado del todo.
    pub asked: u32,
    /// `false` si se ha cortado antes de preguntar por todos.
    pub complete: bool,
}

/// La base pública de avisos de vulnerabilidades, **sin token**: solo recibe nombres y versiones.
pub trait AdvisorySource: Send + Sync {
    /// Los avisos que nombran alguno de estos paquetes (sin filtrar aún por versión).
    fn advisories(
        &self,
        packages: &[Dependency],
    ) -> impl Future<Output = Result<Advisories, FetchError>> + Send;
}

/// La lista de repositorios de este equipo.
#[expect(
    clippy::missing_errors_doc,
    reason = "los errores son los tipos, ya descritos"
)]
pub trait LocalRepoStore: Send + Sync {
    /// Los que caben en la lista.
    const MAX: usize = 500;

    fn local_repos(&self) -> Result<Vec<StoredRepo>, DataError>;
    /// Añade las que no estén ya.
    fn add_local_repos(&self, paths: &[PathBuf]) -> Result<(), DataError>;
    fn remove_local_repo(&self, id: &str) -> Result<(), DataError>;
    /// `None`: automático; vacío: ninguno.
    fn group_local_repos(&self, ids: &[String], group: Option<&str>) -> Result<(), DataError>;
}
