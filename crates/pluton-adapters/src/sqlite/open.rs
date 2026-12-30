//! Abrir la caché: permisos, ajustes, versión, migraciones y recreación si el archivo no sirve.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode, OpenFlags};
use rusqlite_migration::{M, MigrationDefinitionError, Migrations};

/// Cada versión nueva del esquema se añade al final; nunca se cambia una ya publicada.
pub(super) const STEPS: &[M<'static>] = &[
    M::up(include_str!("schema.sql")),
    M::up(include_str!("repo_failures.sql")),
    M::up(include_str!("details.sql")),
    M::up(include_str!("alert_package.sql")),
    M::up(include_str!("audit.sql")),
    M::up(include_str!("alert_location.sql")),
];
pub(super) const MIGRATIONS: Migrations<'static> = Migrations::from_slice(STEPS);

/// Primera versión sin el fallo que podía corromper una base en WAL.
const MIN_SQLITE: (u32, u32, u32) = (3, 51, 3);
/// Archivos que acompañan a la base.
pub(super) const COMPANIONS: [&str; 3] = ["-wal", "-shm", "-journal"];
/// Bloqueo compartido mientras se usa la base y exclusivo para recrearla.
pub(super) const USE_LOCK: &str = ".lock";
/// Bloqueo exclusivo mientras se abre: la creación y las migraciones van de una en una.
pub(super) const SETUP_LOCK: &str = ".setup";
/// Espera máxima a que otro proceso termine de abrirla. Con el disco saturado, cada apertura tarda varios segundos.
const SETUP_WAIT: Duration = Duration::from_mins(1);
/// Lo mismo para una base ocupada: al abrirla (otro proceso puede estar cerrándola) y ya en uso.
const OPEN_BUSY: Duration = Duration::from_secs(20);
const BUSY: Duration = Duration::from_secs(5);
/// Para saber si de verdad la tiene abierta alguien.
const USE_WAIT: Duration = Duration::from_millis(500);
const SETUP_RETRY: Duration = Duration::from_millis(20);

/// Por qué no se pudo abrir. Solo lo inservible se borra: un disco lleno o un archivo ocupado, no.
#[derive(Debug)]
pub(super) enum OpenError {
    Unusable,
    /// Habría que recrearla, pero otro proceso la está usando o abriendo.
    InUse,
    Other,
}

impl From<io::Error> for OpenError {
    fn from(_: io::Error) -> Self {
        Self::Other
    }
}

impl From<rusqlite::Error> for OpenError {
    fn from(error: rusqlite::Error) -> Self {
        // Un SQL que no encaja con lo que hay (por ejemplo, una tabla que ya existe) llega en su propia variante.
        if matches!(error, rusqlite::Error::SqlInputError { .. }) {
            return Self::Unusable;
        }
        match error.sqlite_error_code() {
            // `Unknown` es el error genérico: por ejemplo, un esquema que no es el de esta versión.
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt | ErrorCode::Unknown) => {
                Self::Unusable
            }
            _ => Self::Other,
        }
    }
}

impl From<rusqlite_migration::Error> for OpenError {
    fn from(error: rusqlite_migration::Error) -> Self {
        match error {
            rusqlite_migration::Error::MigrationDefinition(
                MigrationDefinitionError::DatabaseTooFarAhead,
            ) => Self::Unusable,
            rusqlite_migration::Error::RusqliteError { err, .. } => err.into(),
            _ => Self::Other,
        }
    }
}

pub(super) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Deja en 0600 un archivo propio que ya existe. Un enlace o cualquier otra cosa es un error.
fn restrict(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_file() => {
            // Los acompañantes pueden desaparecer entre medias si otro proceso cierra la base.
            match fs::set_permissions(path, Permissions::from_mode(0o600)) {
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
                result => result.map(|()| true),
            }
        }
        Ok(_) => Err(ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Carpeta 0700. Devuelve la ruta sin enlaces intermedios, para abrirla sin seguir ninguno.
fn prepare_folder(path: &Path) -> io::Result<PathBuf> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(ErrorKind::InvalidInput.into());
    };
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    if !fs::symlink_metadata(folder)?.is_dir() {
        return Err(ErrorKind::InvalidInput.into());
    }
    fs::set_permissions(folder, Permissions::from_mode(0o700))?;
    Ok(folder.canonicalize()?.join(name))
}

/// Archivo en 0600, creado si no existe.
fn private_file(path: &Path) -> io::Result<File> {
    restrict(path)?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
}

/// La base y sus acompañantes en 0600.
fn prepare_files(path: &Path) -> io::Result<()> {
    drop(private_file(path)?);
    for suffix in COMPANIONS {
        restrict(&with_suffix(path, suffix))?;
    }
    Ok(())
}

fn not_locked(error: &TryLockError) -> OpenError {
    match error {
        TryLockError::WouldBlock => OpenError::InUse,
        TryLockError::Error(_) => OpenError::Other,
    }
}

/// Espera, con límite, a ser el único que está abriendo la base.
fn setup_lock(path: &Path) -> Result<File, OpenError> {
    let file = private_file(&with_suffix(path, SETUP_LOCK))?;
    wait_for(&file, SETUP_WAIT)?;
    Ok(file)
}

/// El bloqueo en exclusiva, esperando como mucho `wait`.
fn wait_for(file: &File, wait: Duration) -> Result<(), OpenError> {
    let deadline = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                thread::sleep(SETUP_RETRY);
            }
            Err(error) => return Err(not_locked(&error)),
        }
    }
}

pub(super) fn is_supported(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
    let mut next = || parts.next().flatten();
    matches!((next(), next(), next()), (Some(a), Some(b), Some(c)) if (a, b, c) >= MIN_SQLITE)
}

fn configure(path: &Path) -> Result<Connection, OpenError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let mut connection = Connection::open_with_flags(path, flags)?;
    // Antes de la primera consulta: hasta pedir la versión lee el archivo.
    connection.busy_timeout(OPEN_BUSY)?;
    let version: String = connection.query_row("SELECT sqlite_version()", [], |row| row.get(0))?;
    if !is_supported(&version) {
        return Err(OpenError::Other);
    }
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    // Lo borrado (un repositorio que se excluye) no queda legible en el espacio libre del archivo.
    connection.pragma_update(None, "secure_delete", "ON")?;
    let check: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if check != "ok" {
        return Err(OpenError::Unusable);
    }
    MIGRATIONS.to_latest(&mut connection)?;
    connection.busy_timeout(BUSY)?;
    connection.set_prepared_statement_cache_capacity(64);
    Ok(connection)
}

/// Una base abierta. El bloqueo se suelta al destruirlo, después de cerrar la conexión.
pub(super) struct Opened {
    pub(super) connection: Connection,
    pub(super) lock: File,
    /// Se borró lo que había: se han perdido también las cuentas guardadas.
    pub(super) recreated: bool,
}

/// Abre o crea la base. Si el archivo está corrupto o es de una versión posterior, se borran **solo** él y sus
/// acompañantes y se empieza de cero: es una caché. Nunca se borra mientras otro proceso la tiene abierta.
pub(super) fn open(path: &Path) -> Result<Opened, OpenError> {
    let path = prepare_folder(path)?;
    let _setup = setup_lock(&path)?;
    let lock = private_file(&with_suffix(&path, USE_LOCK))?;
    // Solo se toma en exclusiva con el bloqueo de apertura, así que aquí no puede estar ocupado por otra apertura.
    lock.try_lock_shared().map_err(|error| not_locked(&error))?;
    prepare_files(&path)?;
    let (connection, recreated) = match configure(&path) {
        Err(OpenError::Unusable) => {
            lock.unlock()?;
            // Un proceso recién lanzado hereda por un instante los bloqueos de quien lo lanza: no es que esté en uso.
            wait_for(&lock, USE_WAIT)?;
            tracing::warn!("the local cache could not be used and is created again");
            for file in std::iter::once(path.clone())
                .chain(COMPANIONS.iter().map(|suffix| with_suffix(&path, suffix)))
            {
                match fs::remove_file(file) {
                    Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                    _ => {}
                }
            }
            prepare_files(&path)?;
            let connection = configure(&path)?;
            lock.unlock()?;
            lock.try_lock_shared().map_err(|error| not_locked(&error))?;
            (connection, true)
        }
        opened => (opened?, false),
    };
    Ok(Opened {
        connection,
        lock,
        recreated,
    })
}
