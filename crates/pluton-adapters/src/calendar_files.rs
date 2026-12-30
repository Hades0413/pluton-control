//! Escribir el `.ics` en la ruta que elija la persona, y solo ahí: absoluta (o desde `~`), acabada en `.ics`, en una
//! carpeta que exista y sin seguir enlaces. Se sustituye de una vez y queda solo para su dueño.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use pluton_application::ports::{CalendarFileError, CalendarFiles};

const MAX_PATH: usize = 4096;

#[derive(Debug, Clone, Default)]
pub struct LocalCalendarFiles {
    home: Option<PathBuf>,
}

impl LocalCalendarFiles {
    /// `home` es lo que sustituye a un `~/` inicial.
    #[must_use]
    pub fn new(home: Option<PathBuf>) -> Self {
        Self { home }
    }
}

fn resolve(home: Option<&Path>, path: &str) -> Option<PathBuf> {
    if path.len() > MAX_PATH || path.chars().any(char::is_control) {
        return None;
    }
    let target = match path.strip_prefix("~/") {
        Some(rest) => home?.join(rest),
        None => PathBuf::from(path),
    };
    let ics = target
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ics"));
    let plain = target
        .components()
        .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    (target.is_absolute() && ics && plain).then_some(target)
}

fn write(target: &Path, text: &str) -> Result<(), CalendarFileError> {
    let folder = target.parent().ok_or(CalendarFileError::Path)?;
    if !folder.is_dir() {
        return Err(CalendarFileError::Path);
    }
    // Un enlace o una carpeta con ese nombre no se pisan.
    if fs::symlink_metadata(target).is_ok_and(|found| !found.is_file()) {
        return Err(CalendarFileError::Path);
    }
    let name = target.file_name().ok_or(CalendarFileError::Path)?;
    let temporary = folder.join(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    let replace = || -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, target)
    };
    replace().map_err(|error| {
        fs::remove_file(&temporary).ok();
        tracing::warn!(kind = %error.kind(), "the calendar could not be written");
        CalendarFileError::Io
    })
}

impl CalendarFiles for LocalCalendarFiles {
    async fn write(&self, path: &str, text: String) -> Result<String, CalendarFileError> {
        let target = resolve(self.home.as_deref(), path).ok_or(CalendarFileError::Path)?;
        let shown = target.display().to_string();
        tokio::task::spawn_blocking(move || write(&target, &text))
            .await
            .map_err(|_| CalendarFileError::Io)??;
        Ok(shown)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use pluton_application::ports::{CalendarFileError, CalendarFiles};

    use super::LocalCalendarFiles;

    #[tokio::test]
    async fn writes_only_an_ics_file_in_an_existing_folder() {
        let home = std::env::temp_dir().join(format!("pluton-ics-{}", std::process::id()));
        fs::create_dir_all(home.join("folder.ics")).unwrap();
        fs::write(home.join("other.txt"), "keep").unwrap();
        symlink(home.join("other.txt"), home.join("link.ics")).unwrap();
        let files = LocalCalendarFiles::new(Some(home.clone()));

        let written = files.write("~/out.ics", "one".to_owned()).await.unwrap();
        files.write(&written, "two".to_owned()).await.unwrap();

        assert_eq!(fs::read_to_string(&written).unwrap(), "two");
        let mode = fs::metadata(&written).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let missing = home.join("missing/x.ics").display().to_string();
        let climbing = format!("{}/a/../x.ics", home.display());
        for path in [
            "relative.ics",
            "~/notes.txt",
            "~/folder.ics",
            "~/link.ics",
            "/a\nb.ics",
            missing.as_str(),
            climbing.as_str(),
        ] {
            assert_eq!(
                files.write(path, "x".to_owned()).await,
                Err(CalendarFileError::Path),
                "{path}"
            );
        }
        assert_eq!(fs::read_to_string(home.join("other.txt")).unwrap(), "keep");
        fs::remove_dir_all(home).unwrap();
    }
}
