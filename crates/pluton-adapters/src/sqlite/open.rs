//! Abrir la caché: permisos, ajustes, versión, migraciones y recreación si el archivo no sirve.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags};
use rusqlite_migration::{M, MigrationDefinitionError, Migrations};

/// Cada versión nueva del esquema se añade al final; nunca se cambia una ya publicada.
const STEPS: &[M<'static>] = &[M::up(include_str!("schema.sql"))];
pub(super) const MIGRATIONS: Migrations<'static> = Migrations::from_slice(STEPS);

/// Primera versión sin el fallo que podía corromper una base en WAL.
const MIN_SQLITE: (u32, u32, u32) = (3, 51, 3);
/// Archivos que acompañan a la base.
pub(super) const COMPANIONS: [&str; 3] = ["-wal", "-shm", "-journal"];

/// Por qué no se pudo abrir. Solo lo inservible se borra: un disco lleno o un archivo ocupado, no.
#[derive(Debug)]
pub(super) enum OpenError {
    Unusable,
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
            fs::set_permissions(path, Permissions::from_mode(0o600))?;
            Ok(true)
        }
        Ok(_) => Err(ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Carpeta 0700 y archivos 0600. Devuelve la ruta sin enlaces intermedios, para abrirla sin seguir ninguno.
fn prepare(path: &Path) -> io::Result<PathBuf> {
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
    let path = folder.canonicalize()?.join(name);
    if !restrict(&path)? {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
    }
    for suffix in COMPANIONS {
        restrict(&with_suffix(&path, suffix))?;
    }
    Ok(path)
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
    let version: String = connection.query_row("SELECT sqlite_version()", [], |row| row.get(0))?;
    if !is_supported(&version) {
        return Err(OpenError::Other);
    }
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    let check: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if check != "ok" {
        return Err(OpenError::Unusable);
    }
    MIGRATIONS.to_latest(&mut connection)?;
    connection.set_prepared_statement_cache_capacity(64);
    Ok(connection)
}

/// Abre o crea la base. Si el archivo está corrupto o es de una versión posterior, se borran **solo** él y sus
/// acompañantes y se empieza de cero: es una caché.
pub(super) fn open(path: &Path) -> Result<Connection, OpenError> {
    let path = prepare(path)?;
    match configure(&path) {
        Err(OpenError::Unusable) => {
            tracing::warn!("the local cache could not be used and is created again");
            for file in std::iter::once(path.clone())
                .chain(COMPANIONS.iter().map(|suffix| with_suffix(&path, suffix)))
            {
                match fs::remove_file(file) {
                    Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                    _ => {}
                }
            }
            configure(&prepare(&path)?)
        }
        opened => opened,
    }
}
