//! La lista de repositorios de «Git local»: `repos.json`, con las mismas garantías que el resto del estado.

use std::path::PathBuf;

use pluton_application::ports::{DataError, LocalRepoStore};
use pluton_domain::git::StoredRepo;
use serde::{Deserialize, Serialize};

use super::LocalState;

const REPOS: &str = "repos.json";
/// De sobra para una persona; más no se guardan.
const MAX_REPOS: usize = 500;

#[derive(Serialize, Deserialize, Default)]
struct ReposFile {
    /// El siguiente id: no se reutilizan.
    #[serde(default)]
    next: u64,
    #[serde(default)]
    repos: Vec<RepoRecord>,
}

#[derive(Serialize, Deserialize)]
struct RepoRecord {
    id: String,
    path: String,
}

impl LocalRepoStore for LocalState {
    fn local_repos(&self) -> Result<Vec<StoredRepo>, DataError> {
        let file: ReposFile = self.read(REPOS)?;
        Ok(file
            .repos
            .into_iter()
            .map(|repo| StoredRepo {
                id: repo.id,
                path: PathBuf::from(repo.path),
            })
            .collect())
    }

    fn add_local_repos(&self, paths: &[PathBuf]) -> Result<(), DataError> {
        // Leer primero: un archivo dañado o más nuevo corta en vez de perder la lista.
        self.read::<ReposFile>(REPOS)?;
        self.rewrite(REPOS, |mut file: ReposFile| {
            let mut full = false;
            for path in paths.iter().filter_map(|path| path.to_str()) {
                if file.repos.iter().any(|repo| repo.path == path) {
                    continue;
                }
                if file.repos.len() >= MAX_REPOS {
                    full = true;
                    break;
                }
                file.next += 1;
                file.repos.push(RepoRecord {
                    id: format!("r{}", file.next),
                    path: path.to_owned(),
                });
            }
            (file, full)
        })
        .and_then(|full| if full { Err(DataError) } else { Ok(()) })
    }

    fn remove_local_repo(&self, id: &str) -> Result<(), DataError> {
        self.read::<ReposFile>(REPOS)?;
        self.rewrite(REPOS, |mut file: ReposFile| {
            file.repos.retain(|repo| repo.id != id);
            (file, ())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use pluton_application::ports::LocalRepoStore;

    use super::LocalState;

    #[test]
    fn the_list_is_kept_private_versioned_and_without_repeats() {
        let dir = std::env::temp_dir().join(format!("pluton-repos-{}", std::process::id()));
        let state = LocalState::new(Some(dir.clone()));
        let paths = [PathBuf::from("/srv/a"), PathBuf::from("/srv/b")];

        state.add_local_repos(&paths).unwrap();
        state.add_local_repos(&paths[..1]).unwrap();
        state.remove_local_repo("r1").unwrap();
        state.add_local_repos(&paths).unwrap();

        let ids: Vec<_> = state
            .local_repos()
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, ["r2", "r3"]);
        let file = dir.join("repos.json");
        assert!(fs::read_to_string(&file).unwrap().contains("\"version\":1"));
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::write(&file, "{\"version\":99}").unwrap();
        assert!(state.local_repos().is_err());
        assert!(state.add_local_repos(&paths).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"version\":99}");
        fs::remove_dir_all(dir).unwrap();
    }
}
