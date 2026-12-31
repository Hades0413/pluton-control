//! De los tipos del dominio a lo que viaja a la ventana, y de lo que pide la ventana al dominio.

use pluton_domain::git::{
    Area, Blame, BlameLine, CloneOutcome, ConflictSide, FileDiff, FileState, FoundRepo, FoundRepos,
    GitAction, GitFile, GitProblem, History, LocalBranch, LocalCommit, LocalCommitDetail,
    LocalRepo, LocalRepos, Operation, Outcome, PullMode, RemoteBranch, RepoProblem, ResetMode,
    Stash, State, Tag,
};

use crate::git::{
    BlameDto, BlameLineDto, CloneOutcomeDto, ConflictSideDto, FoundRepoDto, FoundReposDto,
    GitActionDto, GitAreaDto, GitFileDto, GitFileStatusDto, GitOperationDto, GitOutcomeDto,
    GitProblemDto, GitStashDto, GitStateDto, GitTagDto, LocalBranchDto, LocalCommitDetailDto,
    LocalCommitDto, LocalFileDiffDto, LocalHistoryDto, LocalRepoDto, LocalRepoProblemDto,
    LocalReposDto, PullModeDto, RemoteBranchDto, ResetModeDto,
};

macro_rules! same_variants {
    ($from:ty => $to:ty { $($variant:ident),+ }) => {
        impl From<$from> for $to {
            fn from(value: $from) -> Self {
                match value {
                    $(<$from>::$variant => Self::$variant),+
                }
            }
        }
    };
}

pub(crate) use same_variants;

same_variants!(RepoProblem => LocalRepoProblemDto { Missing, NotARepo, NotTrusted, Unreadable });
same_variants!(FileState => GitFileStatusDto {
    Added, Modified, Deleted, Renamed, Untracked, TypeChanged, Conflicted
});
same_variants!(Operation => GitOperationDto { Merge, Rebase, CherryPick, Revert });
same_variants!(GitProblem => GitProblemDto {
    GitMissing, RepoUnavailable, Invalid, Changed, NothingToCommit, NoAuthor, Secrets,
    SigningFailed, HookFailed, Conflicts, DirtyTree, BranchExists, BranchNotMerged, RemoteAhead,
    Diverged, NoRemote, AgentEmpty, AuthFailed, Network, Rejected, TimedOut, Cancelled, Locked,
    IgnoredFiles, NotPossible, PatchRejected, Failed
});
same_variants!(GitAreaDto => Area { Staged, Unstaged });
same_variants!(PullModeDto => PullMode { FastForward, Merge, Rebase });
same_variants!(ConflictSideDto => ConflictSide { Current, Incoming, AsIs });
same_variants!(ResetModeDto => ResetMode { Soft, Mixed });

pub(crate) fn all<T, U: From<T>>(items: Vec<T>) -> Vec<U> {
    items.into_iter().map(Into::into).collect()
}

impl From<LocalRepo> for LocalRepoDto {
    fn from(repo: LocalRepo) -> Self {
        let summary = repo.summary;
        Self {
            id: repo.id,
            name: repo.name,
            folder: repo.folder,
            group: repo.group,
            branch: summary.branch,
            ahead: summary.ahead,
            behind: summary.behind,
            changed: summary.changed,
            conflicts: summary.conflicts,
            github: summary.github,
            problem: summary.problem.map(Into::into),
        }
    }
}

impl From<LocalRepos> for LocalReposDto {
    fn from(list: LocalRepos) -> Self {
        Self {
            git_version: list.git_version,
            repos: all(list.repos),
        }
    }
}

impl From<FoundRepo> for FoundRepoDto {
    fn from(repo: FoundRepo) -> Self {
        Self {
            id: repo.id,
            name: repo.name,
            folder: repo.folder,
            added: repo.added,
        }
    }
}

impl From<FoundRepos> for FoundReposDto {
    fn from(found: FoundRepos) -> Self {
        Self {
            folder: found.folder,
            repos: all(found.repos),
            truncated: found.truncated,
        }
    }
}

impl From<GitFile> for GitFileDto {
    fn from(file: GitFile) -> Self {
        Self {
            path: file.path,
            previous_path: file.previous_path,
            status: file.status.into(),
            sensitive: file.sensitive,
        }
    }
}

impl From<LocalBranch> for LocalBranchDto {
    fn from(branch: LocalBranch) -> Self {
        Self {
            name: branch.name,
            sha: branch.sha,
            current: branch.current,
            upstream: branch.upstream,
            upstream_gone: branch.upstream_gone,
            ahead: branch.ahead,
            behind: branch.behind,
            merged: branch.merged,
            updated_at: branch.updated_at,
        }
    }
}

impl From<RemoteBranch> for RemoteBranchDto {
    fn from(branch: RemoteBranch) -> Self {
        Self {
            name: branch.name,
            sha: branch.sha,
        }
    }
}

impl From<Tag> for GitTagDto {
    fn from(tag: Tag) -> Self {
        Self {
            name: tag.name,
            sha: tag.sha,
        }
    }
}

impl From<Stash> for GitStashDto {
    fn from(stash: Stash) -> Self {
        Self {
            sha: stash.sha,
            message: stash.message,
            created_at: stash.created_at,
            backup: stash.backup,
        }
    }
}

impl From<State> for GitStateDto {
    fn from(state: State) -> Self {
        let repo = state.repo;
        Self {
            repo: LocalRepo {
                id: state.id,
                name: state.name,
                folder: state.folder,
                group: state.group,
                summary: repo.summary,
            }
            .into(),
            head: repo.head,
            upstream: repo.upstream,
            operation: repo.operation.map(Into::into),
            staged: all(repo.staged),
            unstaged: all(repo.unstaged),
            conflicts: all(repo.conflicts),
            truncated: repo.truncated,
            branches: all(repo.branches),
            remote_branches: all(repo.remote_branches),
            remotes: repo.remotes,
            tags: all(repo.tags),
            stashes: all(repo.stashes),
            author: repo.author,
            signs: repo.signs,
            last_message: repo.last_message,
            last_pushed: repo.last_pushed,
            fetched_at: repo.fetched_at,
            undo: state.undo.map(Into::into),
            redo: state.redo.map(Into::into),
            worktrees: all(repo.worktrees),
        }
    }
}

impl From<LocalCommit> for LocalCommitDto {
    fn from(commit: LocalCommit) -> Self {
        Self {
            sha: commit.sha,
            parents: commit.parents,
            message: commit.message,
            author: commit.author,
            date: commit.date,
            branches: commit.branches,
            remote_branches: commit.remote_branches,
            tags: commit.tags,
        }
    }
}

impl From<History> for LocalHistoryDto {
    fn from(history: History) -> Self {
        Self {
            commits: all(history.commits),
            truncated: history.truncated,
        }
    }
}

impl From<LocalCommitDetail> for LocalCommitDetailDto {
    fn from(commit: LocalCommitDetail) -> Self {
        Self {
            sha: commit.sha,
            parents: commit.parents,
            title: commit.title,
            body: commit.body,
            author: commit.author,
            date: commit.date,
            files: all(commit.files),
            more_files: commit.more_files,
            url: commit.url,
        }
    }
}

impl From<FileDiff> for LocalFileDiffDto {
    fn from(diff: FileDiff) -> Self {
        Self {
            file: diff.file.into(),
            hunks: diff.hunks,
        }
    }
}

impl From<BlameLine> for BlameLineDto {
    fn from(line: BlameLine) -> Self {
        Self {
            line: line.line,
            sha: line.sha,
            author: line.author,
            date: line.date,
            message: line.message,
            text: line.text,
        }
    }
}

impl From<Blame> for BlameDto {
    fn from(blame: Blame) -> Self {
        Self {
            lines: all(blame.lines),
            withheld: blame.withheld,
            truncated: blame.truncated,
        }
    }
}

impl From<Outcome> for GitOutcomeDto {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Done(state) => Self::Done {
                state: Box::new((*state).into()),
            },
            Outcome::Failed {
                problem,
                output,
                state,
            } => Self::Failed {
                problem: problem.into(),
                output,
                state: state.map(|state| Box::new((*state).into())),
            },
        }
    }
}

impl From<CloneOutcome> for CloneOutcomeDto {
    fn from(outcome: CloneOutcome) -> Self {
        match outcome {
            CloneOutcome::Done(repo) => Self::Done { repo: repo.into() },
            CloneOutcome::NoFolder => Self::NoFolder,
            CloneOutcome::Failed { problem, output } => Self::Failed {
                problem: problem.into(),
                output,
            },
        }
    }
}

impl From<GitActionDto> for GitAction {
    #[expect(
        clippy::too_many_lines,
        reason = "una rama por acción, sin lógica propia"
    )]
    fn from(action: GitActionDto) -> Self {
        use GitActionDto as Dto;
        match action {
            Dto::Stage { paths } => Self::Stage { paths },
            Dto::StageAll => Self::StageAll,
            Dto::Unstage { paths } => Self::Unstage { paths },
            Dto::UnstageAll => Self::UnstageAll,
            Dto::StageHunk { path, hunk } => Self::StageHunk { path, hunk },
            Dto::UnstageHunk { path, hunk } => Self::UnstageHunk { path, hunk },
            Dto::Discard { paths } => Self::Discard { paths },
            Dto::Commit {
                message,
                amend,
                allow_secrets,
                co_authors,
            } => Self::Commit {
                message,
                amend,
                allow_secrets,
                co_authors,
            },
            Dto::UndoCommit => Self::UndoCommit,
            Dto::CreateBranch { name, from, switch } => Self::CreateBranch { name, from, switch },
            Dto::SwitchBranch { name } => Self::SwitchBranch { name },
            Dto::TrackBranch { remote_branch } => Self::TrackBranch { remote_branch },
            Dto::RenameBranch { name, new_name } => Self::RenameBranch { name, new_name },
            Dto::DeleteBranch { name, force } => Self::DeleteBranch { name, force },
            Dto::Merge { branch } => Self::Merge { branch },
            Dto::Rebase { onto } => Self::Rebase { onto },
            Dto::CherryPick { sha } => Self::CherryPick { sha },
            Dto::Revert { sha } => Self::Revert { sha },
            Dto::ResetTo { sha, mode } => Self::ResetTo {
                sha,
                mode: mode.into(),
            },
            Dto::ResolveConflict { path, side } => Self::ResolveConflict {
                path,
                side: side.into(),
            },
            Dto::ContinueOperation => Self::ContinueOperation,
            Dto::AbortOperation => Self::AbortOperation,
            Dto::Fetch { any_key } => Self::Fetch { any_key },
            Dto::Pull { mode, any_key } => Self::Pull {
                mode: mode.into(),
                any_key,
            },
            Dto::Push {
                replace,
                any_key,
                allow_secrets,
            } => Self::Push {
                replace,
                any_key,
                allow_secrets,
            },
            Dto::StashSave { message, untracked } => Self::StashSave { message, untracked },
            Dto::StashApply { sha, remove } => Self::StashApply { sha, remove },
            Dto::StashDrop { sha } => Self::StashDrop { sha },
            Dto::CreateTag { name, sha, message } => Self::CreateTag { name, sha, message },
            Dto::DeleteTag { name } => Self::DeleteTag { name },
            Dto::PushTag {
                name,
                any_key,
                allow_secrets,
            } => Self::PushTag {
                name,
                any_key,
                allow_secrets,
            },
            Dto::StageLines { path, hunk, lines } => Self::StageLines { path, hunk, lines },
            Dto::UnstageLines { path, hunk, lines } => Self::UnstageLines { path, hunk, lines },
            Dto::DiscardHunk { path, hunk } => Self::DiscardHunk { path, hunk },
            Dto::SquashMerge { branch } => Self::SquashMerge { branch },
            Dto::RebaseInteractive { base, steps } => Self::RebaseInteractive {
                base,
                steps: all(steps),
            },
            Dto::CherryPickMany { shas } => Self::CherryPickMany { shas },
            Dto::SaveConflict {
                path,
                version,
                text,
            } => Self::SaveConflict {
                path,
                version,
                text,
            },
            Dto::RestoreFile { sha, path } => Self::RestoreFile { sha, path },
            Dto::Ignore {
                path,
                scope,
                untrack,
            } => Self::Ignore {
                path,
                scope: scope.into(),
                untrack,
            },
            Dto::DeleteRemoteBranch { name, any_key } => Self::DeleteRemoteBranch { name, any_key },
            Dto::RemoveWorktree { worktree } => Self::RemoveWorktree { worktree },
            Dto::Undo { token } => Self::Undo { token },
            Dto::Redo { token } => Self::Redo { token },
        }
    }
}
