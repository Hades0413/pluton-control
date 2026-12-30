//! Buscar repositorios en una carpeta, sin seguir enlaces y sin recorrer el disco entero.

use std::collections::VecDeque;
use std::fs;
use std::path::Path;

use pluton_domain::commit::is_commit_sha;
use pluton_domain::git::Found;

use super::guard::read_small;

const MAX_DEPTH: usize = 5;
const MAX_FOLDERS: usize = 20_000;
const MAX_FOUND: usize = 500;
/// Dependencias, compilados y cachés: ahí no hay proyectos propios.
const SKIPPED: [&str; 3] = ["node_modules", "target", ".cache"];

/// De lo que se lee para reconocerlos.
const MAX_HEAD: u64 = 4096;

fn small(path: &Path) -> Option<String> {
    String::from_utf8(read_small(path, MAX_HEAD)?).ok()
}

/// Con un `HEAD` que git entienda: un `.git` a medias no es un repositorio.
fn is_repository(folder: &Path) -> bool {
    let dot = folder.join(".git");
    let dir = match small(&dot) {
        Some(text) => match text.strip_prefix("gitdir:") {
            Some(target) => folder.join(target.trim()),
            None => return false,
        },
        None => dot,
    };
    small(&dir.join("HEAD"))
        .is_some_and(|head| head.starts_with("ref: refs/") || is_commit_sha(head.trim_end()))
        && (dir.join("objects").is_dir() || dir.join("commondir").is_file())
}

/// Por niveles: si se llega al tope, lo que queda fuera es lo más hondo.
pub(super) fn repositories(root: &Path) -> Found {
    let mut queue = VecDeque::from([(root.to_owned(), 0)]);
    let mut paths = Vec::new();
    let mut seen = 1;
    let mut truncated = false;
    while let Some((folder, depth)) = queue.pop_front() {
        if is_repository(&folder) {
            if paths.len() == MAX_FOUND {
                truncated = true;
                break;
            }
            // Los nombres que no son texto no se pueden guardar.
            if folder.to_str().is_some() {
                paths.push(folder);
            }
            continue;
        }
        if depth == MAX_DEPTH {
            continue;
        }
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            // `file_type` no sigue enlaces.
            if !entry.file_type().is_ok_and(|kind| kind.is_dir())
                || SKIPPED.iter().any(|name| entry.file_name() == *name)
            {
                continue;
            }
            if seen == MAX_FOLDERS {
                truncated = true;
                break;
            }
            seen += 1;
            queue.push_back((entry.path(), depth + 1));
        }
    }
    paths.sort();
    Found { paths, truncated }
}
