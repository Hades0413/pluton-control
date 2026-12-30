//! Escribe la nota en la carpeta que la persona ha elegido, y en ningún otro sitio. Nunca a través de un enlace
//! simbólico, nunca sobre lo que no sea un archivo de texto suyo y siempre de una vez.

use std::fs::{self, File, TryLockError};
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pluton_application::ports::{NoteChange, NoteFileError, NoteFiles};
use pluton_domain::note::MarksDamaged;

use crate::config::replace;

/// Muy por encima de lo que ocupa la nota más lo que alguien le añada a mano.
const MAX_NOTE: u64 = 1024 * 1024;

/// Lo que se espera a que otro proceso suelte la carpeta.
const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_RETRY: Duration = Duration::from_millis(50);
/// Lo que se espera a la escritura entera: una carpeta de red puede no contestar nunca.
const WRITE_WAIT: Duration = Duration::from_secs(20);

/// Las copias comparten el aviso de «escribiendo»: mientras una escritura siga colgada no se empieza otra.
#[derive(Debug, Clone, Default)]
pub struct LocalNoteFiles {
    busy: Arc<AtomicBool>,
}

struct Done(Arc<AtomicBool>);

impl Drop for Done {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn lock_folder(folder: &File) -> Result<(), NoteFileError> {
    let started = Instant::now();
    // Entre la aplicación y la CLI. Donde el sistema de archivos no deja bloquear, se sigue sin ello.
    while let Err(TryLockError::WouldBlock) = folder.try_lock() {
        if started.elapsed() >= LOCK_WAIT {
            return Err(NoteFileError::Io);
        }
        std::thread::sleep(LOCK_RETRY);
    }
    Ok(())
}

fn current(path: &Path) -> Result<Option<String>, NoteFileError> {
    match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(NoteFileError::Io),
        // Un enlace, un directorio o una tubería no son la nota.
        Ok(found) if !found.is_file() || found.len() > MAX_NOTE => Err(NoteFileError::Unsafe),
        Ok(_) => {
            let mut text = String::new();
            File::open(path)
                .and_then(|file| file.take(MAX_NOTE).read_to_string(&mut text))
                .map_err(|_| NoteFileError::Unsafe)?;
            Ok(Some(text))
        }
    }
}

fn rewrite(
    folder: &str,
    name: &str,
    change: &(dyn Fn(Option<&str>) -> Result<String, MarksDamaged> + Sync),
) -> Result<String, NoteFileError> {
    let folder = Path::new(folder);
    let plain_name = Path::new(name).file_name() == Some(name.as_ref());
    if !folder.is_absolute() || !plain_name {
        return Err(NoteFileError::Unsafe);
    }
    // La carpeta puede ser un enlace que la persona ha elegido; lo de dentro, no.
    let folder = fs::canonicalize(folder).map_err(|_| NoteFileError::Folder)?;
    let lock = File::open(&folder).map_err(|_| NoteFileError::Folder)?;
    if !lock.metadata().is_ok_and(|found| found.is_dir()) {
        return Err(NoteFileError::Folder);
    }
    lock_folder(&lock)?;
    let target = folder.join(name);
    // Si alguien la guarda mientras se prepara, se vuelve a partir de lo suyo.
    for _ in 0..3 {
        let before = current(&target)?;
        let after = change(before.as_deref()).map_err(|_| NoteFileError::Marks)?;
        if current(&target)? == before {
            if before.as_deref() != Some(after.as_str()) {
                replace(&target, &after).map_err(|_| NoteFileError::Io)?;
            }
            return Ok(target.display().to_string());
        }
    }
    Err(NoteFileError::Io)
}

impl NoteFiles for LocalNoteFiles {
    async fn rewrite(
        &self,
        folder: &str,
        name: &str,
        change: NoteChange,
    ) -> Result<String, NoteFileError> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err(NoteFileError::Io);
        }
        let done = Done(Arc::clone(&self.busy));
        let (folder, name) = (folder.to_owned(), name.to_owned());
        // En otro hilo: el disco no detiene al resto de la aplicación.
        let writing = tokio::task::spawn_blocking(move || {
            let _done = done;
            rewrite(&folder, &name, &*change)
        });
        tokio::time::timeout(WRITE_WAIT, writing)
            .await
            .map_err(|_| NoteFileError::Io)?
            .map_err(|_| NoteFileError::Io)?
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use pluton_application::ports::{NoteFileError, NoteFiles};
    use pluton_domain::note::{BEGIN, END, merge};

    use super::{LocalNoteFiles, rewrite};

    #[test]
    fn keeps_what_the_person_wrote_and_never_follows_a_link_or_leaves_the_folder() {
        let root = std::env::temp_dir().join(format!("pluton-note-{}", std::process::id()));
        let vault = root.join("vault");
        fs::create_dir_all(&vault).unwrap();
        let folder = vault.to_str().unwrap();
        let outside = root.join("outside.md");
        fs::write(&outside, "untouched").unwrap();
        let block = |body: &str| format!("{BEGIN}\n{body}\n{END}");
        let write = |name: &str, body: &str| {
            let block = block(body);
            rewrite(folder, name, &|old| merge(old, "# h", &block))
        };

        let path = write("week.md", "one").unwrap();
        let mine = fs::read_to_string(&path).unwrap() + "my own line\n";
        fs::write(&path, &mine).unwrap();
        write("week.md", "two").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            mine.replace("one", "two")
        );

        fs::write(&path, "rewritten by hand").unwrap();
        assert_eq!(write("week.md", "three"), Err(NoteFileError::Marks));
        assert_eq!(fs::read_to_string(&path).unwrap(), "rewritten by hand");

        symlink(&outside, vault.join("link.md")).unwrap();
        assert_eq!(write("link.md", "x"), Err(NoteFileError::Unsafe));
        assert_eq!(write("../outside.md", "x"), Err(NoteFileError::Unsafe));
        assert_eq!(write("sub/week.md", "x"), Err(NoteFileError::Unsafe));
        assert_eq!(fs::read_to_string(&outside).unwrap(), "untouched");

        let missing = root.join("missing");
        let missing = rewrite(missing.to_str().unwrap(), "w.md", &|old| {
            merge(old, "# h", &block("x"))
        });
        assert_eq!(missing, Err(NoteFileError::Folder));
        fs::remove_dir_all(&root).unwrap();
    }

    /// Con la carpeta cogida por otro, se rinde en un plazo, sin detener el hilo, y mientras tanto no acumula otra.
    #[tokio::test(start_paused = false)]
    async fn a_folder_held_by_someone_else_neither_blocks_nor_piles_up() {
        let folder = std::env::temp_dir().join(format!("pluton-note-lock-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let held = fs::File::open(&folder).unwrap();
        held.lock().unwrap();
        let files = LocalNoteFiles::default();
        let write = || {
            files.rewrite(
                folder.to_str().unwrap(),
                "week.md",
                Box::new(|_| Ok("text".to_owned())),
            )
        };
        let started = std::time::Instant::now();
        let mut ticks = 0;
        let first = write();
        tokio::pin!(first);
        let second = async {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            write().await
        };
        tokio::pin!(second);
        let mut refused = None;
        let result = loop {
            tokio::select! {
                result = &mut first => break result,
                result = &mut second, if refused.is_none() => refused = Some(result),
                () = tokio::time::sleep(std::time::Duration::from_millis(200)) => ticks += 1,
            }
        };

        assert_eq!(result, Err(NoteFileError::Io));
        assert_eq!(refused, Some(Err(NoteFileError::Io)));
        assert!(ticks > 5, "the executor was blocked");
        assert!(started.elapsed() < std::time::Duration::from_secs(15));
        held.unlock().unwrap();
        assert!(write().await.is_ok());
        fs::remove_dir_all(&folder).unwrap();
    }
}
