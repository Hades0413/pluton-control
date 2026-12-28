//! Lo decidido por la persona y lo ya avisado, en `$XDG_STATE_HOME/pluton-control`. No es caché (no se puede volver a
//! descargar) ni configuración (no va en dotfiles): borrar la caché o la configuración no lo toca.
//!
//! JSON con versión de esquema, solo para su dueño y sustituido de una vez. Un archivo que no se entiende no aparta
//! nada y se conserva como `.bak` al escribir encima; uno de una versión más nueva no se toca.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use pluton_application::Context;
use pluton_application::ports::{DataError, NoticeStore, TriageStore};
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::notice::{Known, NoticeClass, NoticeMemory};
use pluton_domain::time::Timestamp;
use pluton_domain::triage::{Mute, Triage};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::config::{create_dir, replace, restrict};

const SCHEMA: u32 = 1;
/// Muy por encima de lo que ocupan los máximos del dominio.
const MAX_FILE: u64 = 4 * 1024 * 1024;
const TRIAGE: &str = "triage.json";
const NOTICES: &str = "notices.json";

/// `state_home` es `XDG_STATE_HOME`; si falta o no es absoluto se usa `~/.local/state`.
#[must_use]
pub fn state_dir(state_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match state_home.filter(|path| path.is_absolute()) {
        Some(path) => path.to_owned(),
        None => home.filter(|path| path.is_absolute())?.join(".local/state"),
    };
    Some(base.join("pluton-control"))
}

/// Sin directorio no se recuerda nada y no se puede guardar.
#[derive(Debug, Clone, Default)]
pub struct LocalState {
    dir: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct Versioned<T> {
    version: u32,
    #[serde(flatten)]
    body: T,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

#[derive(Serialize, Deserialize, Default)]
struct TriageFile {
    #[serde(default)]
    mutes: Vec<MuteRecord>,
}

#[derive(Serialize, Deserialize)]
struct MuteRecord {
    key: String,
    owner: String,
    repo: Option<String>,
    level: u8,
    revision: String,
    decided_at: i64,
    until: Option<i64>,
}

#[derive(Serialize, Deserialize, Default)]
struct NoticeFile {
    watched: Vec<(u64, i64)>,
    checked: Vec<(u64, u8, i64)>,
    known: Vec<KnownRecord>,
    pending: Vec<String>,
    pending_since: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct KnownRecord {
    key: String,
    account: u64,
    owner: String,
    repo: Option<String>,
    repo_id: Option<u64>,
    level: u8,
    class: u8,
    last_seen: i64,
}

fn class_code(class: NoticeClass) -> u8 {
    match class {
        NoticeClass::LeakedSecret => 0,
        NoticeClass::CriticalAlert => 1,
        NoticeClass::BrokenCi => 2,
        NoticeClass::FailedDeployment => 3,
        NoticeClass::Token => 4,
    }
}

fn class_of(code: u8) -> Option<NoticeClass> {
    NoticeClass::ALL
        .into_iter()
        .find(|&class| class_code(class) == code)
}

/// Qué hay en un archivo.
enum Stored<T> {
    Missing,
    Read(T),
    Damaged,
    Newer,
}

fn load<T: DeserializeOwned>(path: &Path) -> Stored<T> {
    let mut text = String::new();
    let read = match fs::metadata(path) {
        Ok(found) if found.is_file() => {
            File::open(path).and_then(|file| file.take(MAX_FILE + 1).read_to_string(&mut text))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Stored::Missing,
        Ok(_) | Err(_) => return Stored::Damaged,
    };
    if read.is_err() || text.len() as u64 > MAX_FILE {
        return Stored::Damaged;
    }
    match serde_json::from_str::<Version>(&text) {
        Ok(found) if found.version > SCHEMA => Stored::Newer,
        Ok(_) => serde_json::from_str::<Versioned<T>>(&text)
            .map_or(Stored::Damaged, |file| Stored::Read(file.body)),
        Err(_) => Stored::Damaged,
    }
}

impl LocalState {
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> Result<T, DataError> {
        let Some(dir) = &self.dir else {
            return Ok(T::default());
        };
        match load(&dir.join(name)) {
            Stored::Missing => Ok(T::default()),
            Stored::Read(found) => Ok(found),
            Stored::Damaged | Stored::Newer => Err(DataError),
        }
    }

    /// Lee, cambia y sustituye con el directorio bloqueado, que vale entre procesos.
    fn rewrite<F, R>(&self, name: &str, change: impl FnOnce(F) -> (F, R)) -> Result<R, DataError>
    where
        F: Serialize + DeserializeOwned + Default,
    {
        let dir = self.dir.as_deref().ok_or(DataError)?;
        let write = || -> io::Result<Option<R>> {
            create_dir(dir)?;
            let lock = File::open(dir)?;
            lock.lock()?;
            let path = dir.join(name);
            let current = match load::<F>(&path) {
                Stored::Missing => F::default(),
                Stored::Read(found) => found,
                Stored::Damaged => {
                    fs::rename(&path, dir.join(format!("{name}.bak")))?;
                    F::default()
                }
                Stored::Newer => return Ok(None),
            };
            let (body, result) = change(current);
            let text = serde_json::to_string(&Versioned {
                version: SCHEMA,
                body,
            })?;
            if text.len() as u64 > MAX_FILE {
                return Ok(None);
            }
            replace(&path, &text)?;
            restrict(&path)?;
            Ok(Some(result))
        };
        match write() {
            Ok(Some(result)) => Ok(result),
            Ok(None) => Err(DataError),
            Err(error) => {
                tracing::warn!(kind = %error.kind(), "the local state could not be saved");
                Err(DataError)
            }
        }
    }
}

fn triage_of(file: TriageFile) -> Triage {
    Triage {
        mutes: file
            .mutes
            .into_iter()
            .map(|mute| Mute {
                key: mute.key,
                owner: mute.owner,
                repo: mute.repo,
                level: mute.level,
                revision: mute.revision,
                decided_at: Timestamp(mute.decided_at),
                until: mute.until.map(Timestamp),
            })
            .collect(),
    }
}

fn triage_file(triage: Triage) -> TriageFile {
    TriageFile {
        mutes: triage
            .mutes
            .into_iter()
            .map(|mute| MuteRecord {
                key: mute.key,
                owner: mute.owner,
                repo: mute.repo,
                level: mute.level,
                revision: mute.revision,
                decided_at: mute.decided_at.0,
                until: mute.until.map(|at| at.0),
            })
            .collect(),
    }
}

fn memory_of(file: NoticeFile) -> NoticeMemory {
    NoticeMemory {
        watched: file
            .watched
            .into_iter()
            .map(|(account, at)| (AccountId(account), Timestamp(at)))
            .collect(),
        checked: file
            .checked
            .into_iter()
            .filter_map(|(repo, class, at)| Some(((RepoId(repo), class_of(class)?), Timestamp(at))))
            .collect(),
        known: file
            .known
            .into_iter()
            .filter_map(|known| {
                let found = Known {
                    account: AccountId(known.account),
                    owner: known.owner,
                    repo: known.repo,
                    repo_id: known.repo_id.map(RepoId),
                    level: known.level,
                    class: class_of(known.class)?,
                    last_seen: Timestamp(known.last_seen),
                };
                Some((known.key, found))
            })
            .collect(),
        pending: file.pending.into_iter().collect(),
        pending_since: file.pending_since.map(Timestamp),
    }
}

fn memory_file(memory: &NoticeMemory) -> NoticeFile {
    NoticeFile {
        watched: memory
            .watched
            .iter()
            .map(|(account, at)| (account.0, at.0))
            .collect(),
        checked: memory
            .checked
            .iter()
            .map(|(&(repo, class), at)| (repo.0, class_code(class), at.0))
            .collect(),
        known: memory
            .known
            .iter()
            .map(|(key, known)| KnownRecord {
                key: key.clone(),
                account: known.account.0,
                owner: known.owner.clone(),
                repo: known.repo.clone(),
                repo_id: known.repo_id.map(|repo| repo.0),
                level: known.level,
                class: class_code(known.class),
                last_seen: known.last_seen.0,
            })
            .collect(),
        pending: memory.pending.iter().cloned().collect(),
        pending_since: memory.pending_since.map(|at| at.0),
    }
}

impl TriageStore for LocalState {
    fn triage(&self, _ctx: &Context) -> impl Future<Output = Result<Triage, DataError>> + Send {
        std::future::ready(self.read(TRIAGE).map(triage_of))
    }

    fn update_triage<T: Send>(
        &self,
        _ctx: &Context,
        change: impl FnOnce(&mut Triage) -> T + Send,
    ) -> impl Future<Output = Result<T, DataError>> + Send {
        std::future::ready(self.rewrite(TRIAGE, |file| {
            let mut triage = triage_of(file);
            let result = change(&mut triage);
            (triage_file(triage), result)
        }))
    }
}

impl NoticeStore for LocalState {
    fn notice_memory(
        &self,
        _ctx: &Context,
    ) -> impl Future<Output = Result<NoticeMemory, DataError>> + Send {
        std::future::ready(self.read(NOTICES).map(memory_of))
    }

    fn save_notice_memory(
        &self,
        _ctx: &Context,
        memory: &NoticeMemory,
    ) -> impl Future<Output = Result<(), DataError>> + Send {
        let file = memory_file(memory);
        std::future::ready(self.rewrite(NOTICES, |_: NoticeFile| (file, ())))
    }
}

#[cfg(test)]
mod tests;
