//! [`DataRepository`] sobre SQLite. Una sola conexión en un hilo propio: el `runtime` nunca espera al disco. Cada
//! operación es una transacción y las escrituras van enteras en la suya.

mod audit;
mod codes;
mod open;
mod queries;

#[cfg(test)]
mod tests;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use pluton_application::Context;
use pluton_application::ports::{
    AuditStore, CachedJobs, DataError, DataRepository, RepoDataStatus, RepoFailure, RepoResource,
    RepoUpdate, RunActivity, UpdateStore,
};
use pluton_domain::account::Account;
use pluton_domain::alert::Alert;
use pluton_domain::audit::AuditFacts;
use pluton_domain::ci::{Job, Run};
use pluton_domain::deployment::Deployment;
use pluton_domain::id::{AccountId, RepoId, RunId};
use pluton_domain::pull_request::PullRequest;
use pluton_domain::release::UpdateRecord;
use pluton_domain::repo::Repo;
use pluton_domain::sync::{SyncFailure, SyncState};
use pluton_domain::time::Timestamp;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use tokio::sync::{mpsc, oneshot};

use queries::Owner;

/// Operaciones en espera como mucho; quien llegue después aguarda.
const QUEUE: usize = 64;

/// Ruta de la caché dentro del directorio de datos XDG. `data_home` es `XDG_DATA_HOME`; si falta o no es absoluto se
/// usa `~/.local/share`. La carpeta es exclusiva de la aplicación: al abrirla queda con permisos 0700.
#[must_use]
pub fn cache_path(data_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match data_home.filter(|path| path.is_absolute()) {
        Some(path) => path.to_owned(),
        None => home.filter(|path| path.is_absolute())?.join(".local/share"),
    };
    Some(base.join("pluton-control").join("cache.db"))
}

/// Por qué no se pudo abrir la caché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CacheError {
    /// Habría que recrearla y otro proceso la tiene abierta; no se ha borrado nada.
    #[error("the local cache is in use by another process")]
    InUse,
    #[error("the local cache could not be opened")]
    Unavailable,
}

impl From<open::OpenError> for CacheError {
    fn from(error: open::OpenError) -> Self {
        match error {
            open::OpenError::InUse => Self::InUse,
            open::OpenError::Unusable | open::OpenError::Other => Self::Unavailable,
        }
    }
}

type Task = Box<dyn FnOnce(&mut Connection) + Send>;

pub struct SqliteRepository {
    tasks: Option<mpsc::Sender<Task>>,
    thread: Option<JoinHandle<()>>,
    recreated: bool,
    /// Bloqueo compartido: se suelta después de cerrar la conexión en [`Drop`].
    _lock: File,
}

impl SqliteRepository {
    /// Abre o crea la caché. Bloquea: se llama al arrancar, fuera del `runtime` o con `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// Si la carpeta o el archivo no se pueden usar (por ejemplo, son un enlace) o no hay espacio. Un archivo corrupto
    /// o de una versión posterior no es un error: se crea de nuevo, salvo que otro proceso lo tenga abierto
    /// ([`CacheError::InUse`]).
    pub fn open(path: &Path) -> Result<Self, CacheError> {
        let open::Opened {
            mut connection,
            lock,
            recreated,
        } = open::open(path)?;
        let (tasks, mut queue) = mpsc::channel::<Task>(QUEUE);
        let thread = thread::Builder::new()
            .name("pluton-cache".to_owned())
            .spawn(move || {
                while let Some(task) = queue.blocking_recv() {
                    task(&mut connection);
                }
                if connection.execute_batch("PRAGMA optimize").is_err() {
                    tracing::debug!("the local cache could not be optimized");
                }
            })
            .map_err(|_| CacheError::Unavailable)?;
        Ok(Self {
            tasks: Some(tasks),
            thread: Some(thread),
            recreated,
            _lock: lock,
        })
    }

    /// Al abrirla se borró lo que había, cuentas incluidas.
    #[must_use]
    pub fn was_recreated(&self) -> bool {
        self.recreated
    }

    async fn run<T: Send + 'static>(
        &self,
        ctx: &Context,
        behavior: TransactionBehavior,
        work: impl FnOnce(&Transaction<'_>, &Owner) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, DataError> {
        let owner = Owner::from(ctx);
        let (reply, answer) = oneshot::channel();
        let task: Task = Box::new(move |connection| {
            let result = connection
                .transaction_with_behavior(behavior)
                .and_then(|transaction| {
                    let value = work(&transaction, &owner)?;
                    transaction.commit()?;
                    Ok(value)
                });
            if let Err(error) = &result {
                // El código de SQLite, sin valores de la consulta.
                tracing::warn!(code = ?error.sqlite_error_code(), "a local cache operation failed");
            }
            // Quien preguntó puede haberse cancelado.
            drop(reply.send(result));
        });
        let tasks = self.tasks.as_ref().ok_or(DataError)?;
        tasks.send(task).await.map_err(|_| DataError)?;
        answer.await.map_err(|_| DataError)?.map_err(|_| DataError)
    }

    /// Vuelca el registro de escritura y lo vacía: sus páginas antiguas aún contienen lo borrado. Si otro proceso está
    /// leyendo no se puede y queda para el siguiente volcado; lo borrado ya no se ve, así que no es un fallo.
    async fn truncate_wal(&self) -> Result<(), DataError> {
        let (reply, answer) = oneshot::channel();
        let task: Task = Box::new(move |connection| {
            let busy = connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                row.get::<_, bool>(0)
            });
            if !matches!(busy, Ok(false)) {
                tracing::debug!("the local cache log could not be emptied");
            }
            reply.send(()).ok();
        });
        let tasks = self.tasks.as_ref().ok_or(DataError)?;
        tasks.send(task).await.map_err(|_| DataError)?;
        answer.await.map_err(|_| DataError)
    }

    async fn read<T: Send + 'static>(
        &self,
        ctx: &Context,
        work: impl FnOnce(&Transaction<'_>, &Owner) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, DataError> {
        self.run(ctx, TransactionBehavior::Deferred, work).await
    }

    async fn write(
        &self,
        ctx: &Context,
        work: impl FnOnce(&Transaction<'_>, &Owner) -> rusqlite::Result<()> + Send + 'static,
    ) -> Result<(), DataError> {
        self.run(ctx, TransactionBehavior::Immediate, work).await
    }
}

impl Drop for SqliteRepository {
    /// Espera a que termine lo ya encolado.
    fn drop(&mut self) {
        self.tasks = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("the local cache thread ended badly");
        }
    }
}

impl UpdateStore for SqliteRepository {
    async fn update_record(&self, ctx: &Context) -> Result<Option<UpdateRecord>, DataError> {
        self.read(ctx, queries::update_record).await
    }

    async fn save_update_record(
        &self,
        ctx: &Context,
        record: &UpdateRecord,
    ) -> Result<(), DataError> {
        let record = record.clone();
        self.write(ctx, move |db, owner| {
            queries::save_update_record(db, owner, &record)
        })
        .await
    }
}

impl AuditStore for SqliteRepository {
    async fn audit_facts(&self, ctx: &Context) -> Result<Vec<(RepoId, AuditFacts)>, DataError> {
        self.read(ctx, queries::audit_facts).await
    }

    async fn save_audit_facts(
        &self,
        ctx: &Context,
        repo: RepoId,
        facts: &AuditFacts,
    ) -> Result<(), DataError> {
        let facts = facts.clone();
        self.write(ctx, move |db, owner| {
            queries::save_audit_facts(db, owner, repo, &facts)
        })
        .await
    }
}

impl DataRepository for SqliteRepository {
    async fn accounts(&self, ctx: &Context) -> Result<Vec<Account>, DataError> {
        self.read(ctx, queries::accounts).await
    }

    async fn save_account(&self, ctx: &Context, account: &Account) -> Result<(), DataError> {
        let account = account.clone();
        self.write(ctx, move |db, owner| {
            queries::save_account(db, owner, &account)
        })
        .await
    }

    async fn update_account(&self, ctx: &Context, account: &Account) -> Result<(), DataError> {
        let account = account.clone();
        self.write(ctx, move |db, owner| {
            queries::update_account(db, owner, &account)
        })
        .await
    }

    async fn delete_account(&self, ctx: &Context, account: AccountId) -> Result<(), DataError> {
        self.write(ctx, move |db, owner| {
            queries::delete_account(db, owner, account)
        })
        .await
    }

    async fn repos(&self, ctx: &Context) -> Result<Vec<Repo>, DataError> {
        self.read(ctx, queries::repos).await
    }

    async fn replace_repos(
        &self,
        ctx: &Context,
        account: AccountId,
        repos: &[Repo],
    ) -> Result<(), DataError> {
        let repos = repos.to_vec();
        let dropped = self
            .run(ctx, TransactionBehavior::Immediate, move |db, owner| {
                queries::replace_repos(db, owner, account, &repos)
            })
            .await?;
        if dropped {
            self.truncate_wal().await?;
        }
        Ok(())
    }

    async fn save_repo_data(
        &self,
        ctx: &Context,
        repo: RepoId,
        update: RepoUpdate,
        at: Timestamp,
    ) -> Result<(), DataError> {
        self.write(ctx, move |db, owner| {
            queries::save_repo_data(db, owner, repo, &update, at)
        })
        .await
    }

    async fn repo_data_states(&self, ctx: &Context) -> Result<Vec<RepoDataStatus>, DataError> {
        self.read(ctx, queries::repo_data_states).await
    }

    async fn repo_failures(&self, ctx: &Context) -> Result<Vec<RepoFailure>, DataError> {
        self.read(ctx, queries::repo_failures).await
    }

    async fn save_repo_failures(
        &self,
        ctx: &Context,
        items: &[(RepoId, RepoResource)],
        failure: SyncFailure,
    ) -> Result<(), DataError> {
        let items = items.to_vec();
        self.write(ctx, move |db, owner| {
            queries::save_repo_failures(db, owner, &items, failure)
        })
        .await
    }

    async fn run_activity(&self, ctx: &Context) -> Result<Vec<RunActivity>, DataError> {
        self.read(ctx, queries::run_activity).await
    }

    async fn alerts(&self, ctx: &Context) -> Result<Vec<Alert>, DataError> {
        self.read(ctx, queries::alerts).await
    }

    async fn pull_requests(&self, ctx: &Context) -> Result<Vec<PullRequest>, DataError> {
        self.read(ctx, queries::pull_requests).await
    }

    async fn runs(&self, ctx: &Context) -> Result<Vec<Run>, DataError> {
        self.read(ctx, queries::runs).await
    }

    async fn deciding_runs(&self, ctx: &Context) -> Result<Vec<Run>, DataError> {
        self.read(ctx, queries::deciding_runs).await
    }

    async fn repo_runs(&self, ctx: &Context, repo: RepoId) -> Result<Vec<Run>, DataError> {
        self.read(ctx, move |db, owner| queries::repo_runs(db, owner, repo))
            .await
    }

    async fn deployments(&self, ctx: &Context) -> Result<Vec<Deployment>, DataError> {
        self.read(ctx, queries::deployments).await
    }

    async fn jobs(&self, ctx: &Context, run: RunId) -> Result<CachedJobs, DataError> {
        self.read(ctx, move |db, owner| queries::jobs(db, owner, run))
            .await
    }

    async fn save_jobs(
        &self,
        ctx: &Context,
        run: RunId,
        jobs: &[Job],
        at: Timestamp,
    ) -> Result<(), DataError> {
        let jobs = jobs.to_vec();
        self.write(ctx, move |db, owner| {
            queries::save_jobs(db, owner, run, &jobs, at)
        })
        .await
    }

    async fn sync_states(&self, ctx: &Context) -> Result<Vec<SyncState>, DataError> {
        self.read(ctx, queries::sync_states).await
    }

    async fn save_sync_state(&self, ctx: &Context, state: SyncState) -> Result<(), DataError> {
        self.write(ctx, move |db, owner| {
            queries::save_sync_state(db, owner, state)
        })
        .await
    }
}
