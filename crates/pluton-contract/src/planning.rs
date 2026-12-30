//! El auditor, el calendario de caducidades y la limpieza.

use pluton_application::{
    AuditOverview, CalendarEntryView, Candidate, Inventory, RepoAudit, RuleSummary,
};
use pluton_domain::archive::{ArchiveReason, MONTH_CHOICES};
use pluton_domain::audit::{AuditRule, Check, NaReason, Outcome, RuleLevel, UnknownReason};
use pluton_domain::expiry::ExpiryStatus;
use pluton_domain::repo::Repo;
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::inbox::RepoRefDto;
use crate::repo::VisibilityDto;
use crate::sync::SyncErrorDto;

/// Viaja en los dos sentidos: la persona cambia el nivel de una regla.
macro_rules! both_ways {
    ($($variant:ident),+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
        #[serde(rename_all = "camelCase")]
        #[ts(export, rename = "AuditRule")]
        pub enum AuditRuleDto {
            $($variant),+
        }

        impl From<AuditRule> for AuditRuleDto {
            fn from(rule: AuditRule) -> Self {
                match rule {
                    $(AuditRule::$variant => Self::$variant),+
                }
            }
        }

        impl From<AuditRuleDto> for AuditRule {
            fn from(rule: AuditRuleDto) -> Self {
                match rule {
                    $(AuditRuleDto::$variant => Self::$variant),+
                }
            }
        }
    };
}

both_ways!(
    SecretScanning,
    NoEnvFiles,
    DependabotAlerts,
    BranchProtection,
    SafePullRequestTarget,
    PinnedActions,
    WorkflowPermissions,
    CiPresent,
    SecretScanInCi,
    DependabotConfig,
    Lockfile,
    Gitignore,
    SecurityPolicy,
    License,
    JobTimeouts,
    Readme
);
mirror_enum!(UnknownReasonDto as "UnknownReason" from UnknownReason {
    NotChecked, NoPermission, Plan, Incomplete,
});
mirror_enum!(NaReasonDto as "NotApplicableReason" from NaReason {
    Archived, Fork, Empty, NoCode, NotPublic, NoWorkflows, NoDependencies,
});
mirror_enum!(ExpiryStatusDto as "ExpiryStatus" from ExpiryStatus { Expired, Soon, Later });

/// Viaja en los dos sentidos: la persona elige el nivel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RuleLevel")]
pub enum RuleLevelDto {
    Important,
    Recommended,
    Off,
}

impl From<RuleLevel> for RuleLevelDto {
    fn from(level: RuleLevel) -> Self {
        match level {
            RuleLevel::Important => Self::Important,
            RuleLevel::Recommended => Self::Recommended,
            RuleLevel::Off => Self::Off,
        }
    }
}

impl From<RuleLevelDto> for RuleLevel {
    fn from(level: RuleLevelDto) -> Self {
        match level {
            RuleLevelDto::Important => Self::Important,
            RuleLevelDto::Recommended => Self::Recommended,
            RuleLevelDto::Off => Self::Off,
        }
    }
}

/// Cuatro estados. «No se sabe» y «no aplica» nunca cuentan como cumplido ni como fallo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export, rename = "Outcome")]
pub enum OutcomeDto {
    Pass,
    Fail,
    Unknown { reason: UnknownReasonDto },
    NotApplicable { reason: NaReasonDto },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "Check")]
pub struct CheckDto {
    pub rule: AuditRuleDto,
    pub level: RuleLevelDto,
    pub outcome: OutcomeDto,
    /// Nombres de archivos, acciones o trabajos que lo explican.
    pub detail: Vec<String>,
}

impl From<Check> for CheckDto {
    fn from(check: Check) -> Self {
        Self {
            rule: check.rule.into(),
            level: check.level.into(),
            outcome: match check.outcome {
                Outcome::Pass => OutcomeDto::Pass,
                Outcome::Fail => OutcomeDto::Fail,
                Outcome::Unknown(reason) => OutcomeDto::Unknown {
                    reason: reason.into(),
                },
                Outcome::NotApplicable(reason) => OutcomeDto::NotApplicable {
                    reason: reason.into(),
                },
            },
            detail: check.detail,
        }
    }
}

fn web(repo: &Repo) -> String {
    format!("https://github.com/{}/{}", repo.owner, repo.name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoAudit")]
pub struct RepoAuditDto {
    pub repo: RepoRefDto,
    pub visibility: VisibilityDto,
    pub url: String,
    /// `null`: aún sin mirar.
    #[ts(type = "number | null")]
    pub checked_at: Option<i64>,
    pub checks: Vec<CheckDto>,
    /// El `.github/dependabot.yml` que se propone, para copiar.
    pub dependabot_yml: Option<String>,
}

impl From<RepoAudit> for RepoAuditDto {
    fn from(audit: RepoAudit) -> Self {
        Self {
            repo: (&audit.repo).into(),
            visibility: audit.repo.visibility.into(),
            url: web(&audit.repo),
            checked_at: audit.checked_at.map(|at| at.0),
            checks: audit.checks.into_iter().map(Into::into).collect(),
            dependabot_yml: audit.dependabot_yml,
        }
    }
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RuleSummary")]
pub struct RuleSummaryDto {
    pub rule: AuditRuleDto,
    pub level: RuleLevelDto,
    pub failing: u32,
    pub passing: u32,
    pub unknown: u32,
    pub not_applicable: u32,
}

impl From<RuleSummary> for RuleSummaryDto {
    fn from(summary: RuleSummary) -> Self {
        Self {
            rule: summary.rule.into(),
            level: summary.level.into(),
            failing: count(summary.failing),
            passing: count(summary.passing),
            unknown: count(summary.unknown),
            not_applicable: count(summary.not_applicable),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AuditReport")]
pub struct AuditReportDto {
    pub repos: Vec<RepoAuditDto>,
    /// Lo que falta en más repositorios, primero; incluye las reglas apagadas.
    pub rules: Vec<RuleSummaryDto>,
    /// Repositorios aún sin mirar.
    pub pending: u32,
    /// La lectura más antigua de las que se enseñan.
    #[ts(type = "number | null")]
    pub checked_at: Option<i64>,
    /// Se está leyendo GitHub ahora.
    pub running: bool,
    /// Por qué no acabó la última lectura.
    pub error: Option<SyncErrorDto>,
}

impl AuditReportDto {
    #[must_use]
    pub fn new(overview: AuditOverview, running: bool, error: Option<SyncError>) -> Self {
        Self {
            repos: overview.repos.into_iter().map(Into::into).collect(),
            rules: overview.rules.into_iter().map(Into::into).collect(),
            pending: count(overview.pending),
            checked_at: overview.checked_at.map(|at: Timestamp| at.0),
            running,
            error: error.map(Into::into),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Expiration")]
pub struct ExpirationDto {
    /// `null`: la caducidad de un token conectado, que no se edita.
    pub id: Option<u32>,
    pub account_id: Option<String>,
    /// El nombre apuntado o, en un token, el propietario.
    pub name: String,
    /// `AAAA-MM-DD`.
    pub date: String,
    pub purpose: String,
    pub renew_at: String,
    pub notice_days: u16,
    #[ts(type = "number")]
    pub days_left: i64,
    pub status: ExpiryStatusDto,
}

impl From<CalendarEntryView> for ExpirationDto {
    fn from(entry: CalendarEntryView) -> Self {
        Self {
            id: entry.id,
            account_id: entry.account.map(|account| account.0.to_string()),
            name: entry.name,
            date: entry.date.to_string(),
            purpose: entry.purpose,
            renew_at: entry.renew_at,
            notice_days: entry.notice_days,
            days_left: entry.days_left,
            status: entry.status.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "Calendar")]
pub struct CalendarDto {
    /// Por fecha, lo más próximo primero.
    pub entries: Vec<ExpirationDto>,
}

/// Lo que la persona escribe. No hay campo para el valor de una clave.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "ExpirationDraft")]
pub struct ExpirationDraftDto {
    /// `null`: una nueva.
    pub id: Option<u32>,
    pub name: String,
    pub date: String,
    pub purpose: String,
    pub renew_at: String,
    pub notice_days: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "CalendarExport")]
pub struct CalendarExportDto {
    pub path: String,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename = "ArchiveReason")]
pub enum ArchiveReasonDto {
    Inactive { months: u32 },
    NoPullRequests,
    NoCi,
    OpenAlerts { count: u32 },
}

impl From<ArchiveReason> for ArchiveReasonDto {
    fn from(reason: ArchiveReason) -> Self {
        match reason {
            ArchiveReason::Inactive { months } => Self::Inactive { months },
            ArchiveReason::NoPullRequests => Self::NoPullRequests,
            ArchiveReason::NoCi => Self::NoCi,
            ArchiveReason::OpenAlerts { count } => Self::OpenAlerts { count },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ArchiveCandidate")]
pub struct CandidateDto {
    pub repo: RepoRefDto,
    pub url: String,
    #[ts(type = "number | null")]
    pub last_activity: Option<i64>,
    pub reasons: Vec<ArchiveReasonDto>,
}

impl From<Candidate> for CandidateDto {
    fn from(candidate: Candidate) -> Self {
        Self {
            repo: (&candidate.repo).into(),
            url: web(&candidate.repo),
            last_activity: candidate.repo.last_activity.map(|at| at.0),
            reasons: candidate.reasons.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "Inventory")]
pub struct InventoryDto {
    pub months: u16,
    /// Los plazos que se pueden elegir.
    pub choices: Vec<u16>,
    pub suggested: Vec<CandidateDto>,
    pub kept: Vec<CandidateDto>,
}

impl From<Inventory> for InventoryDto {
    fn from(inventory: Inventory) -> Self {
        Self {
            months: inventory.months,
            choices: MONTH_CHOICES.to_vec(),
            suggested: inventory.suggested.into_iter().map(Into::into).collect(),
            kept: inventory.kept.into_iter().map(Into::into).collect(),
        }
    }
}
