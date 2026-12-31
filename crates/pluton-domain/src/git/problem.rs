//! Lo que puede ir mal y cómo se reconoce en lo que escribe git (siempre en `C.UTF-8`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitProblem {
    GitMissing,
    RepoUnavailable,
    Invalid,
    Changed,
    NothingToCommit,
    NoAuthor,
    Secrets,
    SigningFailed,
    HookFailed,
    Conflicts,
    DirtyTree,
    BranchExists,
    BranchNotMerged,
    RemoteAhead,
    Diverged,
    NoRemote,
    AgentEmpty,
    AuthFailed,
    Network,
    Rejected,
    TimedOut,
    Cancelled,
    Locked,
    /// Se pisarían archivos ignorados, que git no guarda: la salida dice cuáles.
    IgnoredFiles,
    /// Git no puede hacerlo sin perder o romper algo.
    NotPossible,
    /// El parche no encaja con lo que hay en la carpeta.
    PatchRejected,
    Failed,
}

/// En orden: la primera que aparezca gana.
const SIGNS: [(GitProblem, &[&str]); 14] = [
    (
        GitProblem::Locked,
        &[
            "index.lock",
            "another git process seems to be running",
            ".lock': file exists",
        ],
    ),
    (
        GitProblem::RepoUnavailable,
        &["detected dubious ownership", "not a git repository (or"],
    ),
    (
        GitProblem::NoAuthor,
        &[
            "please tell me who you are",
            "unable to auto-detect email",
            "empty ident name",
        ],
    ),
    (
        GitProblem::SigningFailed,
        &[
            "failed to sign",
            "gpg failed",
            "couldn't load public key",
            "load key \"",
            "failed to write commit object",
        ],
    ),
    (
        GitProblem::AuthFailed,
        &[
            "permission denied (publickey",
            "permission denied (password",
            "authentication failed",
            "could not read username",
            "could not read password",
            "terminal prompts disabled",
            "host key verification failed",
            "too many authentication failures",
        ],
    ),
    (
        GitProblem::Network,
        &[
            "could not resolve host",
            "could not resolve hostname",
            "connection refused",
            "connection timed out",
            "operation timed out",
            "network is unreachable",
            "no route to host",
            "failed to connect",
            "could not connect",
            "connection reset",
            "connection closed by",
        ],
    ),
    (
        GitProblem::Rejected,
        &[
            "[remote rejected]",
            "protected branch",
            "pre-receive hook declined",
            "the requested url returned error: 403",
            "write access to repository not granted",
        ],
    ),
    (
        GitProblem::RemoteAhead,
        &[
            "(non-fast-forward)",
            "(fetch first)",
            "(stale info)",
            "(remote ref updated since checkout)",
        ],
    ),
    (
        GitProblem::Diverged,
        &[
            "not possible to fast-forward",
            "diverging branches",
            "need to specify how to reconcile",
        ],
    ),
    (
        GitProblem::DirtyTree,
        &[
            "would be overwritten",
            "you have unstaged changes",
            "please commit your changes or stash",
            "your index contains uncommitted changes",
            "please commit or stash them",
        ],
    ),
    (
        GitProblem::Conflicts,
        &[
            "conflict (",
            "automatic merge failed",
            "could not apply",
            "fix conflicts",
            "unmerged files",
            "could not revert",
            "needs merge",
            "conflicts in index",
        ],
    ),
    (GitProblem::BranchNotMerged, &["is not fully merged"]),
    (
        GitProblem::NoRemote,
        &[
            "no configured push destination",
            "no such remote",
            "there is no tracking information",
            "does not appear to be a git repository",
        ],
    ),
    (
        GitProblem::NothingToCommit,
        &["nothing to commit", "no changes added to commit"],
    ),
];

/// `BranchExists` se mira aparte: «a branch named 'x' already exists».
#[must_use]
pub fn classify(output: &str) -> GitProblem {
    let text = output.to_lowercase();
    if text.contains("a branch named") && text.contains("already exists") {
        return GitProblem::BranchExists;
    }
    SIGNS
        .iter()
        .find(|(_, signs)| signs.iter().any(|sign| text.contains(sign)))
        .map_or(GitProblem::Failed, |(problem, _)| *problem)
}

#[cfg(test)]
mod tests {
    use super::{GitProblem, classify};

    #[test]
    fn what_git_says_is_recognised() {
        for (output, problem) in [
            (
                "fatal: Unable to create '/x/.git/index.lock': File exists.",
                GitProblem::Locked,
            ),
            ("Please tell me who you are.", GitProblem::NoAuthor),
            (
                "error: gpg failed to sign the data",
                GitProblem::SigningFailed,
            ),
            (
                "git@host: Permission denied (publickey).\nfatal: Could not read from remote repository.",
                GitProblem::AuthFailed,
            ),
            ("ssh: Could not resolve hostname x", GitProblem::Network),
            (
                " ! [rejected] main -> main (fetch first)",
                GitProblem::RemoteAhead,
            ),
            (
                " ! [remote rejected] main -> main (protected branch hook declined)",
                GitProblem::Rejected,
            ),
            (
                "fatal: Not possible to fast-forward, aborting.",
                GitProblem::Diverged,
            ),
            (
                "error: Your local changes to the following files would be overwritten by merge:",
                GitProblem::DirtyTree,
            ),
            (
                "CONFLICT (content): Merge conflict in a",
                GitProblem::Conflicts,
            ),
            (
                "fatal: a branch named 'x' already exists",
                GitProblem::BranchExists,
            ),
            (
                "error: the branch 'x' is not fully merged.",
                GitProblem::BranchNotMerged,
            ),
            (
                "fatal: No configured push destination.",
                GitProblem::NoRemote,
            ),
            ("something else", GitProblem::Failed),
        ] {
            assert_eq!(classify(output), problem, "{output}");
        }
    }
}
