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
/// Commits que se ordenan a mano o se copian de una vez.
pub const MAX_STEPS: usize = 200;
const MAX_CO_AUTHORS: usize = 20;
/// Un archivo arreglado desde la ventana.
pub const MAX_CONFLICT: usize = 2 * 1024 * 1024;

/// Los ids y las marcas que pone la aplicación.
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_plan(steps: &[super::RebaseStep], message: impl Fn(&String) -> bool) -> bool {
    use super::RebaseChoice as Choice;
    let mut seen = std::collections::HashSet::new();
    // Unir necesita uno antes con el que hacerlo.
    let first = steps.iter().find(|step| step.choice != Choice::Drop);
    !steps.is_empty()
        && steps.len() <= MAX_STEPS
        && first.is_some_and(|step| !matches!(step.choice, Choice::Squash | Choice::Fixup))
        && steps.iter().all(|step| {
            crate::commit::is_commit_sha(&step.sha)
                && seen.insert(&step.sha)
                && match (step.choice, &step.message) {
                    (Choice::Reword | Choice::Squash, Some(text)) => message(text),
                    (Choice::Reword, None) => false,
                    (_, text) => text.is_none(),
                }
        })
}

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
            Action::StageHunk { path, hunk }
            | Action::UnstageHunk { path, hunk }
            | Action::DiscardHunk { path, hunk } => is_repo_path(path) && is_token(hunk),
            Action::StageLines { path, hunk, lines }
            | Action::UnstageLines { path, hunk, lines } => {
                is_repo_path(path)
                    && is_token(hunk)
                    && !lines.is_empty()
                    && lines.is_sorted_by(|one, next| one < next)
            }
            Action::RebaseInteractive { base, steps } => sha(base) && is_plan(steps, written),
            Action::CherryPickMany { shas } => {
                !shas.is_empty() && shas.len() <= MAX_STEPS && shas.iter().all(sha)
            }
            Action::SaveConflict {
                path,
                version,
                text,
            } => is_repo_path(path) && is_token(version) && text.len() <= MAX_CONFLICT,
            Action::RestoreFile { sha: id, path } => sha(id) && is_repo_path(path),
            Action::Ignore { path, .. } => is_repo_path(path) && !path.contains(['\n', '\r']),
            Action::RemoveWorktree { worktree: token }
            | Action::Undo { token }
            | Action::Redo { token } => is_token(token),
            // Al corregir, un mensaje vacío conserva el que había.
            Action::Commit {
                message: text,
                amend,
                co_authors,
                ..
            } => {
                (written(text) || *amend && message(text))
                    && co_authors.len() <= MAX_CO_AUTHORS
                    && co_authors.iter().all(|id| is_token(id))
            }
            Action::CreateBranch {
                name: new, from, ..
            } => name(new) && from.as_ref().is_none_or(|from| sha(from) || name(from)),
            Action::SwitchBranch { name: branch }
            | Action::DeleteBranch { name: branch, .. }
            | Action::TrackBranch {
                remote_branch: branch,
            }
            | Action::Merge { branch }
            | Action::SquashMerge { branch }
            | Action::DeleteRemoteBranch { name: branch, .. }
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
