//! El detalle de un elemento. Los textos son de terceros y van como texto plano: la interfaz nunca los interpreta como
//! HTML. No hay campo para el valor de un secreto; del archivo donde está solo viaja un fragmento ya tapado.

use pluton_domain::alert::AlertState;
use pluton_domain::detail::{
    ChangedFile, CodeLine, DependencyAlertDetail, DependencyScope, DismissedReason, FileStatus,
    LocationKind, MergeState, Mergeable, NoCode, PullRequestDetail, PullState, Relationship,
    Resolution, SecretAlertDetail, SecretCode, SecretLocation, Validity,
};
use pluton_domain::diff::{Diff, DiffHunk, DiffLine, DiffLineKind, NoDiff};
use pluton_domain::pull_request::CommitCi;
use pluton_domain::repo::Repo;
use serde::Serialize;
use ts_rs::TS;

use crate::inbox::{RepoRefDto, SeverityDto};

mirror_enum!(AlertStateDto as "AlertState" from AlertState { Open, Dismissed, Fixed });
mirror_enum!(DependencyScopeDto as "DependencyScope" from DependencyScope { Runtime, Development });
mirror_enum!(RelationshipDto as "Relationship" from Relationship { Direct, Transitive });
mirror_enum!(DismissedReasonDto as "DismissedReason" from DismissedReason {
    FixStarted, Inaccurate, NoBandwidth, NotUsed, TolerableRisk, Other,
});
mirror_enum!(ResolutionDto as "Resolution" from Resolution {
    FalsePositive, WontFix, Revoked, UsedInTests, PatternEdited, PatternDeleted, HiddenByConfig, Other,
});
mirror_enum!(ValidityDto as "Validity" from Validity { Active, Inactive, Unknown });
mirror_enum!(LocationKindDto as "LocationKind" from LocationKind {
    Commit, WikiCommit, Issue, Discussion, PullRequest, ActionsLog, Other,
});
mirror_enum!(NoCodeDto as "NoCode" from NoCode {
    NotACommit, Binary, TooLarge, NoPermission, Gone, Mismatch,
});
mirror_enum!(PullStateDto as "PullState" from PullState { Open, Closed, Merged });
mirror_enum!(FileStatusDto as "FileStatus" from FileStatus {
    Added, Removed, Modified, Renamed, Copied, Changed, Unchanged,
});
mirror_enum!(MergeableDto as "Mergeable" from Mergeable { Yes, No, Unknown });
mirror_enum!(MergeStateDto as "MergeState" from MergeState {
    Clean, Dirty, Blocked, Behind, Unstable, Draft, HasHooks, Unknown,
});
mirror_enum!(CommitCiDto as "CommitCi" from CommitCi {
    Passing, Failing, Running, Inconclusive, NoRuns,
});

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DependencyAlertDetail")]
pub struct DependencyAlertDetailDto {
    pub repo: RepoRefDto,
    pub number: u32,
    pub state: AlertStateDto,
    pub severity: SeverityDto,
    pub package: String,
    pub ecosystem: String,
    pub manifest_path: String,
    pub scope: Option<DependencyScopeDto>,
    pub relationship: Option<RelationshipDto>,
    pub vulnerable_range: Option<String>,
    /// `null` si aún no hay versión que lo arregle.
    pub patched_version: Option<String>,
    pub cve_id: Option<String>,
    pub ghsa_id: Option<String>,
    /// De 0.0 a 10.0.
    pub cvss_score: Option<f64>,
    pub cvss_vector: Option<String>,
    pub summary: String,
    pub description: String,
    pub description_truncated: bool,
    #[ts(type = "number | null")]
    pub published_at: Option<i64>,
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number | null")]
    pub fixed_at: Option<i64>,
    #[ts(type = "number | null")]
    pub dismissed_at: Option<i64>,
    pub dismissed_reason: Option<DismissedReasonDto>,
    pub url: String,
}

impl DependencyAlertDetailDto {
    #[must_use]
    pub fn new(repo: &Repo, detail: DependencyAlertDetail) -> Self {
        Self {
            repo: repo.into(),
            number: detail.number,
            state: detail.state.into(),
            severity: detail.severity.into(),
            package: detail.package,
            ecosystem: detail.ecosystem,
            manifest_path: detail.manifest_path,
            scope: detail.scope.map(Into::into),
            relationship: detail.relationship.map(Into::into),
            vulnerable_range: detail.vulnerable_range,
            patched_version: detail.patched_version,
            cve_id: detail.cve_id,
            ghsa_id: detail.ghsa_id,
            cvss_score: detail.cvss_tenths.map(|tenths| f64::from(tenths) / 10.0),
            cvss_vector: detail.cvss_vector,
            summary: detail.summary,
            description: detail.description,
            description_truncated: detail.description_truncated,
            published_at: detail.published_at.map(|at| at.0),
            updated_at: detail.updated_at.map(|at| at.0),
            created_at: detail.created_at.0,
            fixed_at: detail.fixed_at.map(|at| at.0),
            dismissed_at: detail.dismissed_at.map(|at| at.0),
            dismissed_reason: detail.dismissed_reason.map(Into::into),
            url: detail.url.into_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SecretLocation")]
pub struct SecretLocationDto {
    pub kind: LocationKindDto,
    pub path: Option<String>,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub commit: Option<String>,
    pub url: Option<String>,
}

impl From<SecretLocation> for SecretLocationDto {
    fn from(location: SecretLocation) -> Self {
        Self {
            kind: location.kind.into(),
            path: location.path,
            start_line: location.start_line,
            end_line: location.end_line,
            commit: location.commit,
            url: location
                .url
                .map(pluton_domain::link::GitHubUrl::into_string),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SecretAlertDetail")]
pub struct SecretAlertDetailDto {
    pub repo: RepoRefDto,
    pub number: u32,
    pub secret_type: String,
    pub state: AlertStateDto,
    pub resolution: Option<ResolutionDto>,
    /// `null` si GitHub no la da.
    pub validity: Option<ValidityDto>,
    pub publicly_leaked: Option<bool>,
    pub provider: Option<String>,
    pub push_protection_bypassed: Option<bool>,
    #[ts(type = "number | null")]
    pub push_protection_bypassed_at: Option<i64>,
    pub multi_repo: Option<bool>,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
    #[ts(type = "number | null")]
    pub resolved_at: Option<i64>,
    pub locations: Vec<SecretLocationDto>,
    pub more_locations: bool,
    pub url: String,
}

impl SecretAlertDetailDto {
    #[must_use]
    pub fn new(repo: &Repo, detail: SecretAlertDetail) -> Self {
        Self {
            repo: repo.into(),
            number: detail.number,
            secret_type: detail.secret_type,
            state: detail.state.into(),
            resolution: detail.resolution.map(Into::into),
            validity: detail.validity.map(Into::into),
            publicly_leaked: detail.publicly_leaked,
            provider: detail.provider,
            push_protection_bypassed: detail.push_protection_bypassed,
            push_protection_bypassed_at: detail.push_protection_bypassed_at.map(|at| at.0),
            multi_repo: detail.multi_repo,
            created_at: detail.created_at.0,
            updated_at: detail.updated_at.map(|at| at.0),
            resolved_at: detail.resolved_at.map(|at| at.0),
            locations: detail.locations.into_iter().map(Into::into).collect(),
            more_locations: detail.more_locations,
            url: detail.url.into_string(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CodeLine")]
pub struct CodeLineDto {
    pub number: u32,
    /// Ya tapado.
    pub text: String,
    pub flagged: bool,
}

/// Aunque va tapado, es contenido de un archivo: no se imprime al depurar.
impl std::fmt::Debug for CodeLineDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CodeLine({})", self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "SecretCode")]
pub enum SecretCodeDto {
    Shown {
        path: String,
        commit: String,
        /// Ya tapado.
        title: Option<String>,
        author: Option<String>,
        #[ts(type = "number | null")]
        committed_at: Option<i64>,
        lines: Vec<CodeLineDto>,
        more_lines: bool,
    },
    Withheld {
        reason: NoCodeDto,
    },
}

impl From<CodeLine> for CodeLineDto {
    fn from(line: CodeLine) -> Self {
        Self {
            number: line.number,
            text: line.text,
            flagged: line.flagged,
        }
    }
}

impl From<SecretCode> for SecretCodeDto {
    fn from(code: SecretCode) -> Self {
        match code {
            SecretCode::Shown(snippet) => Self::Shown {
                path: snippet.path,
                commit: snippet.commit,
                title: snippet.title,
                author: snippet.author,
                committed_at: snippet.committed_at.map(|at| at.0),
                more_lines: snippet.more_lines,
                lines: snippet.lines.into_iter().map(Into::into).collect(),
            },
            SecretCode::Withheld(reason) => Self::Withheld {
                reason: reason.into(),
            },
        }
    }
}

mirror_enum!(DiffLineKindDto as "DiffLineKind" from DiffLineKind { Added, Removed, Context });
mirror_enum!(NoDiffDto as "NoDiff" from NoDiff { SecretsFile, Binary, TooLarge, NotSent, OnlySpaces });

#[derive(Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "DiffLine")]
pub struct DiffLineDto {
    pub kind: DiffLineKindDto,
    /// Número en la versión anterior.
    pub old: Option<u32>,
    /// Número en la versión nueva.
    pub new: Option<u32>,
    /// Ya tapado.
    pub text: String,
}

/// Aunque va tapado, es contenido de un archivo: no se imprime al depurar.
impl std::fmt::Debug for DiffLineDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DiffLine({:?}, {:?})", self.old, self.new)
    }
}

impl From<DiffLine> for DiffLineDto {
    fn from(line: DiffLine) -> Self {
        Self {
            kind: line.kind.into(),
            old: line.old,
            new: line.new,
            text: line.text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "DiffHunk")]
pub struct DiffHunkDto {
    pub header: String,
    pub lines: Vec<DiffLineDto>,
}

impl From<DiffHunk> for DiffHunkDto {
    fn from(hunk: DiffHunk) -> Self {
        Self {
            header: hunk.header,
            lines: hunk.lines.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename = "Diff")]
pub enum DiffDto {
    Lines {
        hunks: Vec<DiffHunkDto>,
        truncated: bool,
    },
    Withheld {
        reason: NoDiffDto,
    },
}

impl From<Diff> for DiffDto {
    fn from(diff: Diff) -> Self {
        match diff {
            Diff::Lines { hunks, truncated } => Self::Lines {
                hunks: hunks.into_iter().map(Into::into).collect(),
                truncated,
            },
            Diff::Withheld(reason) => Self::Withheld {
                reason: reason.into(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ChangedFile")]
pub struct ChangedFileDto {
    pub path: String,
    pub previous_path: Option<String>,
    pub status: FileStatusDto,
    pub additions: u32,
    pub deletions: u32,
    pub diff: DiffDto,
}

impl From<ChangedFile> for ChangedFileDto {
    fn from(file: ChangedFile) -> Self {
        Self {
            path: file.path,
            previous_path: file.previous_path,
            status: file.status.into(),
            additions: file.additions,
            deletions: file.deletions,
            diff: file.diff.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullRequestDetail")]
pub struct PullRequestDetailDto {
    pub repo: RepoRefDto,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub state: PullStateDto,
    pub draft: bool,
    pub base_branch: String,
    pub head_branch: String,
    /// El último commit de la rama: lo que se fusiona o se aprueba.
    pub head_sha: String,
    pub description: String,
    pub description_truncated: bool,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    /// Como mucho los 100 primeros.
    pub files: Vec<ChangedFileDto>,
    pub more_files: bool,
    /// De las ejecuciones de Actions en caché del último commit.
    pub ci: CommitCiDto,
    pub mergeable: MergeableDto,
    pub merge_state: MergeStateDto,
    #[ts(type = "number | null")]
    pub created_at: Option<i64>,
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
    pub url: String,
}

impl PullRequestDetailDto {
    #[must_use]
    pub fn new(repo: &Repo, detail: PullRequestDetail, ci: CommitCi) -> Self {
        Self {
            repo: repo.into(),
            number: detail.number,
            title: detail.title,
            author: detail.author,
            state: detail.state.into(),
            draft: detail.draft,
            base_branch: detail.base_branch,
            head_branch: detail.head_branch,
            head_sha: detail.head_sha,
            description: detail.description,
            description_truncated: detail.description_truncated,
            additions: detail.additions,
            deletions: detail.deletions,
            changed_files: detail.changed_files,
            files: detail.files.into_iter().map(Into::into).collect(),
            more_files: detail.more_files,
            ci: ci.into(),
            mergeable: detail.mergeable.into(),
            merge_state: detail.merge_state.into(),
            created_at: detail.created_at.map(|at| at.0),
            updated_at: detail.updated_at.map(|at| at.0),
            url: detail.url.into_string(),
        }
    }
}
