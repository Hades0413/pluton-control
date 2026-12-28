//! El estado local, en una carpeta temporal.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use pluton_application::Context;
use pluton_application::ports::{DataError, NoticeStore, TriageStore};
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::notice::{Known, NoticeClass, NoticeMemory};
use pluton_domain::time::Timestamp;
use pluton_domain::triage::{Mute, Triage};

use super::{LocalState, state_dir};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Self(std::env::temp_dir().join(format!(
            "pluton-state-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }

    fn state(&self) -> LocalState {
        LocalState::new(Some(self.0.clone()))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn run<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(work)
}

fn mute() -> Mute {
    Mute {
        key: "alert:1:2".to_owned(),
        owner: "example-user".to_owned(),
        repo: Some("sample".to_owned()),
        level: 1,
        revision: "High".to_owned(),
        decided_at: Timestamp(10),
        until: Some(Timestamp(20)),
    }
}

fn add(state: &LocalState) -> Result<(), DataError> {
    run(state.update_triage(&Context::local(), |triage| triage.mutes.push(mute())))
}

fn read(state: &LocalState) -> Result<Triage, DataError> {
    run(state.triage(&Context::local()))
}

#[test]
fn keeps_decisions_and_memory_across_instances_only_for_the_owner() {
    let folder = Folder::new();
    let memory = NoticeMemory {
        watched: [(AccountId(1), Timestamp(5))].into(),
        checked: [((RepoId(2), NoticeClass::BrokenCi), Timestamp(6))].into(),
        known: [(
            "ci:2:main:build".to_owned(),
            Known {
                account: AccountId(1),
                owner: "example-user".to_owned(),
                repo: Some("sample".to_owned()),
                repo_id: Some(RepoId(2)),
                level: 1,
                class: NoticeClass::BrokenCi,
                last_seen: Timestamp(7),
            },
        )]
        .into(),
        pending: ["ci:2:main:build".to_owned()].into(),
        pending_since: Some(Timestamp(8)),
    };

    add(&folder.state()).unwrap();
    run(folder
        .state()
        .save_notice_memory(&Context::local(), &memory))
    .unwrap();

    assert_eq!(read(&folder.state()).unwrap().mutes, [mute()]);
    let saved = run(folder.state().notice_memory(&Context::local())).unwrap();
    assert_eq!(saved, memory);
    for name in ["triage.json", "notices.json"] {
        let mode = fs::metadata(folder.0.join(name)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600, "{name}");
    }
    assert_eq!(
        fs::read_dir(&folder.0).unwrap().count(),
        2,
        "sin temporales"
    );
}

#[test]
fn a_damaged_file_is_reported_and_kept_aside() {
    let folder = Folder::new();
    add(&folder.state()).unwrap();
    fs::write(folder.0.join("triage.json"), "{ not json").unwrap();

    assert_eq!(read(&folder.state()), Err(DataError));
    add(&folder.state()).unwrap();

    assert_eq!(read(&folder.state()).unwrap().mutes.len(), 1);
    let kept = fs::read_to_string(folder.0.join("triage.json.bak")).unwrap();
    assert_eq!(kept, "{ not json");
}

#[test]
fn a_file_from_a_newer_version_is_never_overwritten() {
    let folder = Folder::new();
    add(&folder.state()).unwrap();
    let newer = r#"{"version":2,"mutes":[],"other":true}"#;
    fs::write(folder.0.join("triage.json"), newer).unwrap();

    assert_eq!(read(&folder.state()), Err(DataError));
    assert_eq!(add(&folder.state()), Err(DataError));

    assert_eq!(
        fs::read_to_string(folder.0.join("triage.json")).unwrap(),
        newer
    );
}

#[test]
fn without_a_directory_nothing_is_saved() {
    let state = LocalState::default();

    assert_eq!(read(&state).unwrap(), Triage::default());
    assert_eq!(add(&state), Err(DataError));
}

#[test]
fn lives_under_the_state_directory() {
    let home = PathBuf::from("/home/example");

    assert_eq!(
        state_dir(None, Some(&home)),
        Some(home.join(".local/state/pluton-control"))
    );
    assert_eq!(
        state_dir(Some(&PathBuf::from("/state")), Some(&home)),
        Some(PathBuf::from("/state/pluton-control"))
    );
    assert_eq!(state_dir(Some(&PathBuf::from("relative")), None), None);
}
