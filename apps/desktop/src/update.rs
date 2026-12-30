//! Actualizar la aplicación porque la persona lo pide: descargar el `.deb`, comprobarlo y abrirlo con el instalador
//! del sistema, que es quien pide la contraseña. La aplicación no instala ni pide privilegios.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use pluton_adapters::{BuildInfo, LocalPackages};
use pluton_application::ports::{PackageSource, PackageVault, ReleaseSource};
use pluton_application::{DownloadUpdate, GetAppInfo, InstallError, ReadyPackage, verify_package};
use pluton_contract::{DownloadProgressDto, ErrorCodeDto, ReadyUpdateDto, UpdateInstallDto};
use tokio::task::AbortHandle;

use crate::backend::{Core, Ports, Reply, code};

/// Como los enlaces: el archivo va como un solo argumento, sin intérprete.
type Opener = fn(&str) -> io::Result<()>;
pub type Progress = Box<dyn Fn(u64, u64) + Send + Sync>;

/// La parte del núcleo que descarga.
pub trait UpdateBackend {
    fn download_update<'a>(
        &'a self,
        vault: &'a LocalPackages,
        progress: Progress,
    ) -> Reply<'a, ReadyPackage>;
}

fn current() -> String {
    GetAppInfo::new(BuildInfo).execute().version
}

fn failure(error: InstallError) -> ErrorCodeDto {
    match error {
        InstallError::Unsupported => ErrorCodeDto::UpdateUnsupported,
        InstallError::Unavailable => ErrorCodeDto::UpdateUnavailable,
        InstallError::Unverified => ErrorCodeDto::UpdateUnverified,
        InstallError::NotSaved => ErrorCodeDto::UpdateNotSaved,
        InstallError::Source(source) => code(source.into()),
    }
}

impl<P: Ports> UpdateBackend for Core<P> {
    fn download_update<'a>(
        &'a self,
        vault: &'a LocalPackages,
        progress: Progress,
    ) -> Reply<'a, ReadyPackage> {
        Box::pin(async move {
            let current = current();
            download(&self.github, vault, &current, progress).await
        })
    }
}

async fn download<S: ReleaseSource + PackageSource>(
    source: &S,
    vault: &LocalPackages,
    current: &str,
    progress: Progress,
) -> Result<ReadyPackage, ErrorCodeDto> {
    DownloadUpdate {
        source,
        vault,
        current,
    }
    .execute(progress)
    .await
    .map_err(failure)
}

#[derive(Default)]
struct Job {
    running: Option<AbortHandle>,
    ready: Option<ReadyPackage>,
}

/// Una sola descarga a la vez y, como mucho, un paquete listo. Lo listo se olvida al cerrar.
pub struct Updater {
    vault: LocalPackages,
    home: Option<PathBuf>,
    opener: Opener,
    job: Mutex<Job>,
}

impl Updater {
    pub fn new(vault: LocalPackages, home: Option<PathBuf>, opener: Opener) -> Self {
        Self {
            vault,
            home,
            opener,
            job: Mutex::default(),
        }
    }

    pub fn vault(&self) -> &LocalPackages {
        &self.vault
    }

    fn job(&self) -> MutexGuard<'_, Job> {
        self.job.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sin la ruta de la carpeta personal.
    fn shown(&self, path: &Path) -> String {
        match self
            .home
            .as_deref()
            .and_then(|home| path.strip_prefix(home).ok())
        {
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        }
    }

    pub fn state(&self) -> UpdateInstallDto {
        let job = self.job();
        UpdateInstallDto {
            supported: self.vault.arch().is_some(),
            downloading: job.running.as_ref().is_some_and(|task| !task.is_finished()),
            ready: job.ready.as_ref().map(|ready| ReadyUpdateDto {
                version: ready.version.clone(),
                path: self.shown(&ready.path),
                sha256: ready.sha256.clone(),
            }),
        }
    }

    /// Apunta la descarga nueva y corta la anterior: las dos escribirían en el mismo sitio.
    pub fn started(&self, task: AbortHandle) {
        let mut job = self.job();
        job.ready = None;
        if let Some(previous) = job.running.replace(task) {
            previous.abort();
        }
    }

    pub fn finished(&self, ready: ReadyPackage) {
        let mut job = self.job();
        job.running = None;
        job.ready = Some(ready);
    }

    /// Cancelar lo que no está en marcha no es un error.
    pub fn cancel(&self) {
        if let Some(task) = self.job().running.take() {
            task.abort();
        }
    }

    /// Lo abre con el instalador del sistema, después de volver a comprobarlo.
    pub fn open(&self) -> Result<(), ErrorCodeDto> {
        let ready = self.job().ready.clone();
        let ready = ready.ok_or(ErrorCodeDto::UpdateUnavailable)?;
        if let Err(error) = verify_package(&self.vault, &current(), &ready) {
            self.job().ready = None;
            return Err(failure(error));
        }
        let path = ready.path.to_str().ok_or(ErrorCodeDto::OpenLinkFailed)?;
        (self.opener)(path).map_err(|error| {
            tracing::warn!(kind = %error.kind(), "the installer could not be opened");
            ErrorCodeDto::OpenLinkFailed
        })
    }
}

pub fn progress_dto(received: u64, total: u64) -> DownloadProgressDto {
    DownloadProgressDto {
        // El tope del paquete cabe de sobra.
        received: u32::try_from(received).unwrap_or(u32::MAX),
        total: u32::try_from(total).unwrap_or(u32::MAX),
    }
}
