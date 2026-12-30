//! Lo que llega de la ventana se comprueba antes de que acabe en la línea de órdenes.

/// Más largo no es un nombre ni una ruta razonables.
const MAX_NAME: usize = 250;
const MAX_PATH: usize = 4096;

/// Como `git check-ref-format --branch`, y además nunca empieza por `-` (sería una opción).
#[must_use]
pub fn is_ref_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && name != "@"
        && name != "HEAD"
        && !name.chars().any(|c| {
            c.is_control()
                || crate::log::is_direction_or_separator(c)
                || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        && !name
            .split('/')
            .any(|part| part.starts_with('.') || part.as_bytes().ends_with(b".lock"))
}

/// Relativa, sin salir del repositorio y sin tocar su `.git`.
#[must_use]
pub fn is_repo_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH
        && !path.starts_with('/')
        && !path.contains('\0')
        && path
            .trim_end_matches('/')
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git"))
}

/// Más largo no es un mensaje.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// Archivos en una sola acción.
pub const MAX_PATHS: usize = 2000;

impl super::GitAction {
    /// Si todo lo que lleva se puede pasar a git sin que signifique otra cosa.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        use super::GitAction as Action;
        let sha = |sha: &String| crate::commit::is_commit_sha(sha);
        let name = |name: &String| is_ref_name(name);
        let paths = |paths: &Vec<String>| {
            !paths.is_empty()
                && paths.len() <= MAX_PATHS
                && paths.iter().all(|path| is_repo_path(path))
        };
        let message = |text: &String| text.len() <= MAX_MESSAGE && !text.contains('\0');
        let written = |text: &String| message(text) && !text.trim().is_empty();
        match self {
            Action::StageAll
            | Action::UnstageAll
            | Action::UndoCommit
            | Action::ContinueOperation
            | Action::AbortOperation
            | Action::Fetch { .. }
            | Action::Pull { .. }
            | Action::Push { .. } => true,
            Action::Stage { paths: list }
            | Action::Unstage { paths: list }
            | Action::Discard { paths: list } => paths(list),
            Action::StageHunk { path, hunk } | Action::UnstageHunk { path, hunk } => {
                is_repo_path(path)
                    && !hunk.is_empty()
                    && hunk.len() <= 64
                    && hunk.bytes().all(|byte| byte.is_ascii_hexdigit())
            }
            // Al corregir, un mensaje vacío conserva el que había.
            Action::Commit {
                message: text,
                amend,
                ..
            } => written(text) || *amend && message(text),
            Action::CreateBranch {
                name: new, from, ..
            } => name(new) && from.as_ref().is_none_or(|from| sha(from) || name(from)),
            Action::SwitchBranch { name: branch }
            | Action::DeleteBranch { name: branch, .. }
            | Action::TrackBranch {
                remote_branch: branch,
            }
            | Action::Merge { branch }
            | Action::Rebase { onto: branch }
            | Action::DeleteTag { name: branch }
            | Action::PushTag { name: branch, .. } => name(branch),
            Action::RenameBranch {
                name: old,
                new_name,
            } => name(old) && name(new_name),
            Action::CherryPick { sha: id }
            | Action::Revert { sha: id }
            | Action::ResetTo { sha: id, .. }
            | Action::StashApply { sha: id, .. }
            | Action::StashDrop { sha: id } => sha(id),
            Action::ResolveConflict { path, .. } => is_repo_path(path),
            Action::StashSave { message: text, .. } => message(text),
            Action::CreateTag {
                name: tag,
                sha: id,
                message: text,
            } => name(tag) && sha(id) && text.as_ref().is_none_or(written),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_ref_name, is_repo_path};

    #[test]
    fn branch_names_follow_git_and_never_look_like_options() {
        for name in ["main", "feature/x-1", "release/1.2", "ñandú", "a.b"] {
            assert!(is_ref_name(name), "{name}");
        }
        for name in [
            "",
            "-x",
            "--force",
            "/a",
            "a/",
            ".a",
            "a/.b",
            "a.",
            "a..b",
            "a//b",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[",
            "a\\b",
            "a@{1}",
            "@",
            "HEAD",
            "a.lock",
            "x.lock/y",
            "a\nb",
            "a\u{202e}",
        ] {
            assert!(!is_ref_name(name), "{name:?}");
        }
    }

    #[test]
    fn paths_stay_inside_the_repository() {
        for path in ["a", "a/b.txt", "-x", "with space", ":(glob)**", "dir/"] {
            assert!(is_repo_path(path), "{path}");
        }
        for path in [
            "",
            "/etc/passwd",
            "..",
            "../a",
            "a/../b",
            "a/./b",
            ".",
            "a//b",
            "a\0b",
            ".git/config",
            "x/.GIT/y",
        ] {
            assert!(!is_repo_path(path), "{path:?}");
        }
    }
}
