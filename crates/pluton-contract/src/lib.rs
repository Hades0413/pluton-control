//! DTO que cruzan el límite con la interfaz. Los tipos TypeScript se generan desde aquí.
//!
//! Los identificadores de 64 bits viajan como texto, porque `number` de TypeScript pierde precisión por encima de
//! 2^53. Los instantes son segundos Unix y las duraciones, segundos. Ningún DTO tiene campos para un token o para el
//! valor de un secreto.

use pluton_domain::AppInfo;
use serde::Serialize;
use ts_rs::TS;

/// Enumeración sin datos que replica la del dominio.
macro_rules! mirror_enum {
    ($(#[$doc:meta])* $dto:ident as $ts:literal from $domain:ty { $($variant:ident),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
        #[serde(rename_all = "camelCase")]
        #[ts(export, rename = $ts)]
        pub enum $dto {
            $($variant),+
        }

        impl From<$domain> for $dto {
            fn from(value: $domain) -> Self {
                match value {
                    $(<$domain>::$variant => Self::$variant),+
                }
            }
        }
    };
}

mod account;
mod app;
mod assistant;
mod ci;
mod deployment;
mod detail;
mod extras;
mod git;
mod git_extra;
mod git_from;
mod git_review;
mod git_tools;
mod git_tools_from;
mod inbox;
mod insight;
mod overview;
mod planning;
mod pull_request;
mod remote;
mod repo;
mod report;
mod settings;
mod sync;
mod update;
pub mod views;

pub use account::{AccessStateDto, AccountDto, OwnerTypeDto, TokenIssueDto};
pub use app::{
    AppStatusDto, CommandErrorDto, ErrorCodeDto, RunUpdateDto, SyncActivityDto, SyncRequestDto,
};
pub use assistant::{
    AiLogStepDto, AiMessageDto, AiModelDto, AiPreviewDto, AiProviderDto, AiStopDto, AiSubjectDto,
    AiUpdateDto, AssistantDto, DeviceCodeDto, FeatureCodeDto, FeatureErrorCodeDto, FeatureErrorDto,
    GitHubAppDto, GitHubInstallationDto, GitHubSessionDto, NoteSettingsDto, RepoSharingDto,
    WrittenNoteDto,
};
pub use ci::{
    ConclusionDto, JobDto, RunDetailDto, RunDto, RunStatusDto, RunnerOriginDto, StepDto, StepLogDto,
};
pub use deployment::{DeploymentDto, DeploymentStateDto, RepoDeploymentsDto};
pub use detail::{
    AlertStateDto, ChangedFileDto, CodeLineDto, CommitCiDto, DependencyAlertDetailDto,
    DependencyScopeDto, DiffDto, DiffHunkDto, DiffLineDto, DiffLineKindDto, DismissedReasonDto,
    FileStatusDto, LocationKindDto, MergeStateDto, MergeableDto, NoCodeDto, NoDiffDto,
    PullRequestDetailDto, PullStateDto, RelationshipDto, ResolutionDto, SecretAlertDetailDto,
    SecretCodeDto, SecretLocationDto, ValidityDto,
};
pub use extras::{
    AlertTrendDto, PcDiskDto, PcMemoryDto, PcReportDto, PcStatusDto, PcUpdatesDto, ThemeBaseDto,
    ThemeCatalogDto, ThemeColorsDto, ThemeEntryDto, ThemeProblemDto, ThemeSavedDto, TrendCountDto,
    TrendDayDto, TrendsDto,
};
pub use git::{
    BlameDto, BlameLineDto, CloneOutcomeDto, ConflictSideDto, FoundRepoDto, FoundReposDto,
    GitActionDto, GitAreaDto, GitFileDto, GitFileStatusDto, GitOperationDto, GitOutcomeDto,
    GitProblemDto, GitStashDto, GitStateDto, GitTagDto, LocalBranchDto, LocalCommitDetailDto,
    LocalCommitDto, LocalFileDiffDto, LocalHistoryDto, LocalRepoDto, LocalRepoProblemDto,
    LocalReposDto, PullModeDto, RemoteBranchDto, ResetModeDto,
};
pub use git_extra::{
    CommitHelpDto, GitImageSideDto, GitImageSourceDto, GitImagesDto, GitPersonDto, LocalAppDto,
    LocalAppKindDto, PullPreviewCommitDto, PullPreviewDto,
};
pub use git_review::{
    GitDependencyReportDto, GitFindingDto, GitFindingKindDto, GitLockfileDto, GitReviewDto,
    GitReviewScopeDto, GitVulnerabilityDto, PackageEcosystemDto,
};
pub use git_tools::{
    CodeSearchDto, ConflictBlockDto, ConflictFileDto, ConflictPieceDto, GitCompareDto, GitStepDto,
    GitUndoDto, GitWorktreeDto, IgnoreScopeDto, LostCommitDto, LostCommitsDto, MergePreviewDto,
    RebaseBlockDto, RebaseChoiceDto, RebaseCommitDto, RebasePlanDto, RebaseStepDto,
};
pub use inbox::{
    IconColorDto, InboxItemDto, PostponeDto, PostponedItemDto, PriorityCountDto, PriorityDto,
    RepoRefDto, SeverityDto, TodayDto,
};
pub use insight::{
    AnnotationDto, AnnotationLevelDto, BranchGraphDto, CommitRunDto, DiagnosisDto, GraphBranchDto,
    GraphCommitDto, HistoryRunDto, PullRequestRefDto, RunHistoryDto, RunInfoDto, WorkflowFileDto,
};
pub use overview::{
    CommitDetailDto, PullItemDto, PullsReportDto, RepoCommitDto, RepoContributorDto,
    RepoLanguageDto, RepoOverviewDto, RepoReleaseDto,
};
pub use planning::{
    ArchiveReasonDto, AuditReportDto, AuditRuleDto, CalendarDto, CalendarExportDto, CandidateDto,
    CheckDto, ExpirationDraftDto, ExpirationDto, ExpiryStatusDto, InventoryDto, NaReasonDto,
    OutcomeDto, RepoAuditDto, RuleLevelDto, RuleSummaryDto, UnknownReasonDto,
};
pub use pull_request::PullRequestDto;
pub use remote::{
    MergeMethodDto, RemoteActionDto, RemoteActionKindDto, RemoteDoneDto, RemoteEntryDto,
    RemoteOutcomeDto, RemotePowersDto, TokenWritesDto,
};
pub use repo::{
    AlertCountsDto, AvailabilityDto, CiStatusDto, LabelDto, LabelPolicyDto, RepoDto,
    RepoFreshnessDto, RepoHealthDto, VisibilityDto,
};
pub use report::{
    AccountsReportDto, CiReportDto, CiRunDto, ConnectedAccountDto, DataGapDto, DataStatusDto,
    GapReasonDto, RemovedAccountDto, RepoReportDto, ReposReportDto, TodayReportDto,
};
pub use settings::{
    AutostartDto, AutostartModeDto, ColorSchemeDto, ConfigFileDto, ConfigProblemDto, DensityDto,
    FontsDto, InterfaceDto, LabelEntryDto, LabelRulesDto, LanguageDto, ModuleDto, NoticeClassDto,
    NoticePreferencesDto, PreferenceChangeDto, PreferencesDto, ProblemKindDto, QuietHoursDto,
    SavedViewDto, ScopeDto, SettingsDto, ThemeDto, ViewScreenDto,
};
pub use sync::{ResourceDto, SyncErrorDto, SyncFailureDto, SyncStateDto};
pub use update::{
    DownloadProgressDto, ReadyUpdateDto, UpdateInstallDto, UpdateResultDto, UpdateStatusDto,
};

/// Identidad de la aplicación tal como la recibe la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "AppInfo")]
pub struct AppInfoDto {
    pub name: String,
    pub version: String,
}

impl From<AppInfo> for AppInfoDto {
    fn from(info: AppInfo) -> Self {
        Self {
            name: info.name,
            version: info.version,
        }
    }
}

#[cfg(test)]
mod tests;
