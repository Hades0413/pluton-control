//! El registro de lo hecho en GitHub desde la aplicación. Sin textos: ni títulos ni comentarios.

use pluton_application::ports::{DataError, RemoteJournal};
use pluton_domain::remote::{ActionEntry, ActionKind, ActionOutcome, MAX_ENTRIES};
use pluton_domain::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::LocalState;

const REMOTE: &str = "remote.json";

#[derive(Serialize, Deserialize, Default)]
struct RemoteFile {
    #[serde(default)]
    last: u64,
    #[serde(default)]
    entries: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    id: u64,
    at: i64,
    owner: String,
    repo: String,
    kind: u8,
    target: Option<u64>,
    outcome: u8,
}

/// El orden de `ALL` es el del archivo: solo se añade al final.
fn code(kind: ActionKind) -> u8 {
    ActionKind::ALL
        .iter()
        .position(|&each| each == kind)
        .and_then(|at| u8::try_from(at).ok())
        .unwrap_or(u8::MAX)
}

fn outcome_code(outcome: ActionOutcome) -> u8 {
    match outcome {
        ActionOutcome::Uncertain => 0,
        ActionOutcome::Done => 1,
        ActionOutcome::Refused => 2,
        ActionOutcome::NotSent => 3,
    }
}

fn entry(record: Record) -> Option<ActionEntry> {
    Some(ActionEntry {
        id: record.id,
        at: Timestamp(record.at),
        owner: record.owner,
        repo: record.repo,
        kind: *ActionKind::ALL.get(usize::from(record.kind))?,
        target: record.target,
        outcome: match record.outcome {
            1 => ActionOutcome::Done,
            2 => ActionOutcome::Refused,
            3 => ActionOutcome::NotSent,
            _ => ActionOutcome::Uncertain,
        },
    })
}

impl RemoteJournal for LocalState {
    fn begin(&self, entry: ActionEntry) -> Result<u64, DataError> {
        self.rewrite(REMOTE, |mut file: RemoteFile| {
            file.last += 1;
            let id = file.last;
            file.entries.push(Record {
                id,
                at: entry.at.0,
                owner: entry.owner,
                repo: entry.repo,
                kind: code(entry.kind),
                target: entry.target,
                outcome: outcome_code(entry.outcome),
            });
            let extra = file.entries.len().saturating_sub(MAX_ENTRIES);
            file.entries.drain(..extra);
            (file, id)
        })
    }

    fn finish(
        &self,
        id: u64,
        outcome: ActionOutcome,
        target: Option<u64>,
    ) -> Result<(), DataError> {
        self.rewrite(REMOTE, |mut file: RemoteFile| {
            if let Some(found) = file.entries.iter_mut().rev().find(|each| each.id == id) {
                found.outcome = outcome_code(outcome);
                found.target = found.target.or(target);
            }
            (file, ())
        })
    }

    fn entries(&self) -> Result<Vec<ActionEntry>, DataError> {
        let file: RemoteFile = self.read(REMOTE)?;
        Ok(file.entries.into_iter().filter_map(entry).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("pluton-remote-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn state(&self) -> LocalState {
            LocalState::new(Some(self.0.clone()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn sample(kind: ActionKind, target: Option<u64>) -> ActionEntry {
        ActionEntry {
            id: 0,
            at: Timestamp(1_800_000_000),
            owner: "example-org".to_owned(),
            repo: "alpha".to_owned(),
            kind,
            target,
            outcome: ActionOutcome::Uncertain,
        }
    }

    #[test]
    fn an_action_is_written_before_and_settled_after() {
        let folder = Folder::new("settles");
        let state = folder.state();

        let merge = state.begin(sample(ActionKind::Merge, Some(7))).unwrap();
        let create = state.begin(sample(ActionKind::Create, None)).unwrap();
        assert_eq!(
            state.entries().unwrap()[0].outcome,
            ActionOutcome::Uncertain
        );
        state.finish(create, ActionOutcome::Done, Some(8)).unwrap();
        state.finish(merge, ActionOutcome::Refused, None).unwrap();

        let found = state.entries().unwrap();
        assert_eq!(
            found
                .iter()
                .map(|each| (each.kind, each.target, each.outcome))
                .collect::<Vec<_>>(),
            [
                (ActionKind::Merge, Some(7), ActionOutcome::Refused),
                (ActionKind::Create, Some(8), ActionOutcome::Done)
            ]
        );
    }

    #[test]
    fn it_forgets_the_oldest_and_needs_somewhere_to_write() {
        let folder = Folder::new("forgets");
        let state = folder.state();
        for _ in 0..MAX_ENTRIES + 3 {
            state.begin(sample(ActionKind::Comment, Some(1))).unwrap();
        }
        let found = state.entries().unwrap();
        assert_eq!((found.len(), found[0].id), (MAX_ENTRIES, 4));

        assert!(
            LocalState::new(None)
                .begin(sample(ActionKind::Merge, Some(1)))
                .is_err()
        );
    }
}
