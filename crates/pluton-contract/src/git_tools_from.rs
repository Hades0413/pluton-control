//! De lo avanzado del dominio a lo que viaja a la ventana.

use pluton_domain::git::tools::{
    CodeSearch, Compare, ConflictBlock, ConflictFile, ConflictPiece, IgnoreScope, LostCommit,
    LostCommits, MergePreview, RebaseBlock, RebaseChoice, RebaseCommit, RebasePlan, RebaseStep,
    StepKind, UndoStep, Worktree,
};

use crate::git_from::{all, same_variants};
use crate::git_tools::{
    CodeSearchDto, ConflictBlockDto, ConflictFileDto, ConflictPieceDto, GitCompareDto, GitStepDto,
    GitUndoDto, GitWorktreeDto, IgnoreScopeDto, LostCommitDto, LostCommitsDto, MergePreviewDto,
    RebaseBlockDto, RebaseChoiceDto, RebaseCommitDto, RebasePlanDto, RebaseStepDto,
};

same_variants!(StepKind => GitStepDto {
    Commit, Amend, UndoCommit, SwitchBranch, CreateBranch, RenameBranch, DeleteBranch, Merge,
    Rebase, CherryPick, Revert, Reset, Pull
});
same_variants!(RebaseChoiceDto => RebaseChoice { Pick, Reword, Squash, Fixup, Drop });
same_variants!(RebaseBlock => RebaseBlockDto { Merges, TooMany, NotBelow, Nothing, Busy });
same_variants!(ConflictBlock => ConflictBlockDto {
    Binary, TooBig, Encoding, Deleted, Sensitive, Special
});
same_variants!(IgnoreScopeDto => IgnoreScope { File, Extension, Folder });

impl From<UndoStep> for GitUndoDto {
    fn from(value: UndoStep) -> Self {
        Self {
            token: value.token,
            step: value.step.into(),
            subject: value.subject,
            pushed: value.pushed,
        }
    }
}

impl From<Worktree> for GitWorktreeDto {
    fn from(value: Worktree) -> Self {
        Self {
            id: value.id,
            name: value.name,
            folder: value.folder,
            branch: value.branch,
            current: value.current,
            main: value.main,
            locked: value.locked,
            missing: value.missing,
        }
    }
}

impl From<RebaseStepDto> for RebaseStep {
    fn from(value: RebaseStepDto) -> Self {
        Self {
            sha: value.sha,
            choice: value.choice.into(),
            message: value.message,
        }
    }
}

impl From<RebaseCommit> for RebaseCommitDto {
    fn from(value: RebaseCommit) -> Self {
        Self {
            sha: value.sha,
            message: value.message,
            author: value.author,
            date: value.date,
            pushed: value.pushed,
        }
    }
}

impl From<RebasePlan> for RebasePlanDto {
    fn from(value: RebasePlan) -> Self {
        Self {
            commits: all(value.commits),
            block: value.block.map(Into::into),
        }
    }
}

impl From<ConflictPiece> for ConflictPieceDto {
    fn from(piece: ConflictPiece) -> Self {
        match piece {
            ConflictPiece::Same { text } => Self::Same { text },
            ConflictPiece::Conflict {
                current,
                base,
                incoming,
            } => Self::Conflict {
                current,
                base,
                incoming,
            },
        }
    }
}

impl From<ConflictFile> for ConflictFileDto {
    fn from(value: ConflictFile) -> Self {
        Self {
            path: value.path,
            version: value.version,
            pieces: all(value.pieces),
            current_label: value.current_label,
            incoming_label: value.incoming_label,
            block: value.block.map(Into::into),
        }
    }
}

impl From<MergePreview> for MergePreviewDto {
    fn from(value: MergePreview) -> Self {
        Self {
            known: value.known,
            incoming: value.incoming,
            own: value.own,
            conflicts: value.conflicts,
        }
    }
}

impl From<Compare> for GitCompareDto {
    fn from(value: Compare) -> Self {
        Self {
            files: all(value.files),
            more_files: value.more_files,
            ahead: value.ahead,
            behind: value.behind,
        }
    }
}

impl From<LostCommit> for LostCommitDto {
    fn from(value: LostCommit) -> Self {
        Self {
            sha: value.sha,
            message: value.message,
            author: value.author,
            date: value.date,
        }
    }
}

impl From<CodeSearch> for CodeSearchDto {
    fn from(value: CodeSearch) -> Self {
        Self {
            shas: value.shas,
            searched: value.searched,
            complete: value.complete,
        }
    }
}

impl From<LostCommits> for LostCommitsDto {
    fn from(value: LostCommits) -> Self {
        Self {
            commits: all(value.commits),
            truncated: value.truncated,
        }
    }
}
