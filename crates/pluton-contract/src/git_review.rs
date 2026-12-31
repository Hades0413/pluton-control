//! La revisión de seguridad de un repositorio local, tal como la ve la ventana. Nunca lleva credenciales.

use pluton_domain::git::review::{
    DependencyReport, Finding, FindingKind, Lockfile, PackageEcosystem, Review, ReviewScope,
    Vulnerability,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::git_from::{all, same_variants};
use crate::inbox::SeverityDto;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitReviewScope")]
pub enum GitReviewScopeDto {
    /// Los commits sin subir.
    Outgoing,
    /// Todo lo que sigue git, más esos commits.
    All,
    /// Además, los commits ya subidos.
    History,
}
same_variants!(GitReviewScopeDto => ReviewScope { Outgoing, All, History });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitFindingKind")]
pub enum GitFindingKindDto {
    Secret,
    SensitiveFile,
    LeakedSecret,
    LeakedFile,
    UntrustedCode,
    BroadPermissions,
    UnpinnedAction,
    ScriptInjection,
    HardcodedPassword,
    InsecureTls,
    CodeInjection,
    UnsafeHtml,
    OpenSettings,
    WeakCrypto,
    UnsafeContainer,
    UnpinnedImage,
}
same_variants!(FindingKind => GitFindingKindDto {
    Secret, SensitiveFile, LeakedSecret, LeakedFile, UntrustedCode, BroadPermissions, UnpinnedAction, ScriptInjection,
    HardcodedPassword, InsecureTls, CodeInjection, UnsafeHtml, OpenSettings, WeakCrypto, UnsafeContainer, UnpinnedImage
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitFinding")]
pub struct GitFindingDto {
    pub kind: GitFindingKindDto,
    pub severity: SeverityDto,
    pub path: String,
    pub line: Option<u32>,
    /// El commit que lo añadió; `null` si es de la carpeta.
    pub commit: Option<String>,
    /// Ya no está en la versión actual, pero al subir iría en el historial.
    pub only_history: bool,
    /// La acción o la regla que saltó, si dice algo más que la clase.
    pub detail: Option<String>,
}

impl From<Finding> for GitFindingDto {
    fn from(value: Finding) -> Self {
        Self {
            severity: value.kind.severity().into(),
            kind: value.kind.into(),
            path: value.path,
            line: value.line,
            commit: value.commit,
            only_history: value.only_history,
            detail: value.detail,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PackageEcosystem")]
pub enum PackageEcosystemDto {
    Npm,
    Rust,
    Pip,
    Go,
    Composer,
    Rubygems,
    Nuget,
    Pub,
}
same_variants!(PackageEcosystem => PackageEcosystemDto {
    Npm, Rust, Pip, Go, Composer, Rubygems, Nuget, Pub
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitLockfile")]
pub struct GitLockfileDto {
    pub path: String,
    pub ecosystem: PackageEcosystemDto,
    pub packages: u32,
}

impl From<Lockfile> for GitLockfileDto {
    fn from(value: Lockfile) -> Self {
        Self {
            path: value.path,
            ecosystem: value.ecosystem.into(),
            packages: value.packages,
        }
    }
}

/// Lo que se mira sin salir del equipo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitReview")]
pub struct GitReviewDto {
    /// Commits sin subir que se han mirado.
    pub commits: u32,
    /// Los más graves primero.
    pub findings: Vec<GitFindingDto>,
    /// Los que no caben en la lista.
    pub more: u32,
    /// `false`: algo no se ha podido mirar entero, y que no salga nada no significa que no lo haya.
    pub complete: bool,
    pub lockfiles: Vec<GitLockfileDto>,
    /// Dependencias declaradas sin versiones exactas, o en un formato que no se lee.
    pub unread: Vec<String>,
}

impl From<Review> for GitReviewDto {
    fn from(value: Review) -> Self {
        Self {
            commits: value.commits,
            findings: all(value.findings),
            more: value.more,
            complete: value.complete,
            lockfiles: all(value.lockfiles),
            unread: value.unread,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitVulnerability")]
pub struct GitVulnerabilityDto {
    pub ecosystem: PackageEcosystemDto,
    pub package: String,
    pub version: String,
    /// Los archivos de versiones donde está.
    pub paths: Vec<String>,
    pub ghsa: String,
    pub cve: Option<String>,
    /// `null` si aún no la tiene.
    pub severity: Option<SeverityDto>,
    pub summary: String,
    pub url: String,
    /// El propio paquete es dañino: no basta con actualizarlo.
    pub malware: bool,
    /// La primera versión que lo arregla.
    pub fixed: Option<String>,
}

impl From<Vulnerability> for GitVulnerabilityDto {
    fn from(value: Vulnerability) -> Self {
        Self {
            ecosystem: value.package.ecosystem.into(),
            package: value.package.name,
            version: value.package.version,
            paths: value.paths,
            ghsa: value.ghsa,
            cve: value.cve,
            severity: value.severity.map(Into::into),
            summary: value.summary,
            url: value.url,
            malware: value.malware,
            fixed: value.fixed,
        }
    }
}

/// Lo que se pregunta a la base pública de avisos de GitHub: nombres y versiones, sin token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitDependencyReport")]
pub struct GitDependencyReportDto {
    /// Paquetes preguntados.
    pub packages: u32,
    /// Los que no son de un registro público: no se pregunta por ellos, para no dar su nombre.
    pub skipped: u32,
    /// Las más graves primero.
    pub vulnerabilities: Vec<GitVulnerabilityDto>,
    /// `false` si faltan por preguntar o alguna versión no se ha entendido.
    pub complete: bool,
}

impl From<DependencyReport> for GitDependencyReportDto {
    fn from(value: DependencyReport) -> Self {
        Self {
            packages: value.packages,
            skipped: value.skipped,
            vulnerabilities: all(value.vulnerabilities),
            complete: value.complete,
        }
    }
}
