//! El auditor del estándar: reglas fijas sobre lo que se puede leer de GitHub. Sin puntuaciones: se dice qué cumple,
//! qué no, qué no se puede saber y qué no aplica. Ni «no se puede saber» ni «no aplica» cuentan como fallo ni como
//! cumplido.

use std::collections::{BTreeMap, BTreeSet};

use crate::access::Availability;
use crate::repo::{Repo, Visibility};
use crate::time::Timestamp;

/// El orden de declaración es el de lo que más protege.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AuditRule {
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
    Readme,
}

impl AuditRule {
    pub const ALL: [Self; 16] = [
        Self::SecretScanning,
        Self::NoEnvFiles,
        Self::DependabotAlerts,
        Self::BranchProtection,
        Self::SafePullRequestTarget,
        Self::PinnedActions,
        Self::WorkflowPermissions,
        Self::CiPresent,
        Self::SecretScanInCi,
        Self::DependabotConfig,
        Self::Lockfile,
        Self::Gitignore,
        Self::SecurityPolicy,
        Self::License,
        Self::JobTimeouts,
        Self::Readme,
    ];

    /// Nombre estable, para guardarlo.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::SecretScanning => "secretScanning",
            Self::NoEnvFiles => "noEnvFiles",
            Self::DependabotAlerts => "dependabotAlerts",
            Self::BranchProtection => "branchProtection",
            Self::SafePullRequestTarget => "safePullRequestTarget",
            Self::PinnedActions => "pinnedActions",
            Self::WorkflowPermissions => "workflowPermissions",
            Self::CiPresent => "ciPresent",
            Self::SecretScanInCi => "secretScanInCi",
            Self::DependabotConfig => "dependabotConfig",
            Self::Lockfile => "lockfile",
            Self::Gitignore => "gitignore",
            Self::SecurityPolicy => "securityPolicy",
            Self::License => "license",
            Self::JobTimeouts => "jobTimeouts",
            Self::Readme => "readme",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| rule.key() == key)
    }

    #[must_use]
    pub const fn default_level(self) -> RuleLevel {
        match self {
            Self::SecretScanning
            | Self::NoEnvFiles
            | Self::DependabotAlerts
            | Self::BranchProtection
            | Self::SafePullRequestTarget
            | Self::PinnedActions
            | Self::WorkflowPermissions
            | Self::CiPresent => RuleLevel::Important,
            _ => RuleLevel::Recommended,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleLevel {
    Important,
    Recommended,
    Off,
}

/// Lo que la persona ha cambiado respecto al nivel de partida de cada regla.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleSettings(pub BTreeMap<AuditRule, RuleLevel>);

impl RuleSettings {
    #[must_use]
    pub fn level(&self, rule: AuditRule) -> RuleLevel {
        self.0.get(&rule).copied().unwrap_or(rule.default_level())
    }

    pub fn set(&mut self, rule: AuditRule, level: RuleLevel) {
        if level == rule.default_level() {
            self.0.remove(&rule);
        } else {
            self.0.insert(rule, level);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownReason {
    /// Aún no se ha mirado.
    NotChecked,
    NoPermission,
    /// GitHub no lo ofrece en este repositorio con su plan.
    Plan,
    /// Algún archivo no se pudo leer entero.
    Incomplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NaReason {
    Archived,
    Fork,
    Empty,
    NoCode,
    /// Solo tiene sentido en un repositorio público.
    NotPublic,
    NoWorkflows,
    NoDependencies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    Unknown(UnknownReason),
    NotApplicable(NaReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub rule: AuditRule,
    pub level: RuleLevel,
    pub outcome: Outcome,
    /// Qué falta en concreto: nombres de archivos, acciones o trabajos.
    pub detail: Vec<String>,
}

/// Ecosistema de dependencias, con el nombre que usa Dependabot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ecosystem {
    Cargo,
    Npm,
    Bun,
    Pip,
    Uv,
    GoModules,
    Maven,
    Gradle,
    Composer,
    Bundler,
    Nuget,
    Docker,
    Terraform,
    GithubActions,
}

impl Ecosystem {
    pub const ALL: [Self; 14] = [
        Self::Cargo,
        Self::Npm,
        Self::Bun,
        Self::Pip,
        Self::Uv,
        Self::GoModules,
        Self::Maven,
        Self::Gradle,
        Self::Composer,
        Self::Bundler,
        Self::Nuget,
        Self::Docker,
        Self::Terraform,
        Self::GithubActions,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Npm => "npm",
            Self::Bun => "bun",
            Self::Pip => "pip",
            Self::Uv => "uv",
            Self::GoModules => "gomod",
            Self::Maven => "maven",
            Self::Gradle => "gradle",
            Self::Composer => "composer",
            Self::Bundler => "bundler",
            Self::Nuget => "nuget",
            Self::Docker => "docker",
            Self::Terraform => "terraform",
            Self::GithubActions => "github-actions",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|each| each.name() == name)
    }

    /// Si este ecosistema suele versionar un archivo de versiones exactas.
    const fn has_lockfile(self) -> bool {
        matches!(
            self,
            Self::Cargo | Self::Npm | Self::Bun | Self::Uv | Self::Composer | Self::Bundler
        )
    }
}

/// Lo que dicen los nombres de los archivos de un repositorio.
#[expect(
    clippy::struct_excessive_bools,
    reason = "cada uno es un hecho suelto del repositorio, no un estado"
)]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoFiles {
    pub readme: bool,
    pub license: bool,
    pub gitignore: bool,
    pub security_policy: bool,
    /// Archivos `.env` versionados (los de ejemplo no).
    pub env_files: BTreeSet<String>,
    /// Hay algo más que documentación y ajustes.
    pub has_code: bool,
    /// Dónde hay manifiestos de cada ecosistema: carpetas que empiezan por `/`.
    pub manifests: BTreeSet<(Ecosystem, String)>,
    pub lockfiles: BTreeSet<Ecosystem>,
    /// No se vieron todos los archivos: lo que no está no se da por ausente.
    pub partial: bool,
}

/// Lo que hay en carpetas de terceros o de pruebas no es del proyecto.
const IGNORED: [&str; 7] = [
    "node_modules",
    "vendor",
    "target",
    "testdata",
    "fixtures",
    "third_party",
    "examples",
];
const DOCS: [&str; 7] = ["md", "txt", "rst", "adoc", "png", "jpg", "svg"];
const LICENSES: [&str; 4] = ["license", "licence", "copying", "unlicense"];
const MAX_ENV_FILES: usize = 20;
const MAX_DIRS: usize = 50;

impl RepoFiles {
    /// Anota un archivo (no una carpeta) del árbol, con su ruta desde la raíz.
    pub fn add(&mut self, path: &str) {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let lower = name.to_ascii_lowercase();
        // Un `.env` subido expone sus claves esté donde esté, también en lo que no es del proyecto.
        let env =
            (lower == ".env" || lower.starts_with(".env.") || lower.strip_suffix(".env").is_some())
                && !["example", "sample", "template", "dist", "schema"]
                    .iter()
                    .any(|sample| lower.contains(sample));
        if env && self.env_files.len() < MAX_ENV_FILES {
            self.env_files.insert(path.to_owned());
        }
        if folder.split('/').any(|part| IGNORED.contains(&part)) {
            return;
        }
        let stem = lower.split('.').next().unwrap_or_default();
        let at_top = matches!(
            folder.to_ascii_lowercase().as_str(),
            "" | ".github" | "docs"
        );
        if at_top {
            self.readme |= stem == "readme";
            self.security_policy |= stem == "security";
        }
        if folder.is_empty() {
            self.license |= LICENSES.contains(&stem) || lower.starts_with("license-");
        }
        self.gitignore |= name == ".gitignore";
        let extension = lower.rsplit_once('.').map(|(_, extension)| extension);
        let workflow = folder == ".github/workflows";
        self.has_code |= workflow
            || !(folder.starts_with(".github")
                || folder.starts_with("docs")
                || lower.starts_with('.')
                || LICENSES.contains(&stem)
                || stem == "notice"
                || extension.is_some_and(|extension| DOCS.contains(&extension)));
        let lock = match name {
            "Cargo.lock" => Some(Ecosystem::Cargo),
            "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" | "npm-shrinkwrap.json" => {
                Some(Ecosystem::Npm)
            }
            "bun.lock" | "bun.lockb" => Some(Ecosystem::Bun),
            "uv.lock" => Some(Ecosystem::Uv),
            "composer.lock" => Some(Ecosystem::Composer),
            "Gemfile.lock" => Some(Ecosystem::Bundler),
            _ => None,
        };
        self.lockfiles.extend(lock);
        let manifest = match name {
            "Cargo.toml" => Some(Ecosystem::Cargo),
            "package.json" => Some(Ecosystem::Npm),
            "pyproject.toml" | "Pipfile" | "setup.py" | "requirements.txt" => Some(Ecosystem::Pip),
            "go.mod" => Some(Ecosystem::GoModules),
            "pom.xml" => Some(Ecosystem::Maven),
            "build.gradle" | "build.gradle.kts" => Some(Ecosystem::Gradle),
            "composer.json" => Some(Ecosystem::Composer),
            "Gemfile" => Some(Ecosystem::Bundler),
            "Dockerfile" => Some(Ecosystem::Docker),
            _ if extension == Some("csproj") => Some(Ecosystem::Nuget),
            _ if extension == Some("tf") => Some(Ecosystem::Terraform),
            _ => None,
        };
        if let Some(manifest) = manifest
            && self.manifests.len() < MAX_DIRS
        {
            self.manifests.insert((manifest, format!("/{folder}")));
        }
    }

    /// Los ecosistemas que hay, cada uno con sus carpetas. `bun` y `uv` se reconocen por su archivo de versiones.
    #[must_use]
    pub fn ecosystems(&self, workflows: bool) -> BTreeMap<Ecosystem, Vec<String>> {
        let mut found: BTreeMap<Ecosystem, Vec<String>> = BTreeMap::new();
        for (ecosystem, folder) in &self.manifests {
            let ecosystem = match ecosystem {
                Ecosystem::Npm
                    if self.lockfiles.contains(&Ecosystem::Bun)
                        && !self.lockfiles.contains(&Ecosystem::Npm) =>
                {
                    Ecosystem::Bun
                }
                Ecosystem::Pip if self.lockfiles.contains(&Ecosystem::Uv) => Ecosystem::Uv,
                &other => other,
            };
            let folders = found.entry(ecosystem).or_default();
            // En un espacio de trabajo basta la carpeta de arriba.
            let nested = matches!(
                ecosystem,
                Ecosystem::Cargo | Ecosystem::Npm | Ecosystem::Bun | Ecosystem::Uv
            ) && folders
                .iter()
                .any(|above| above == "/" || folder.starts_with(&format!("{above}/")));
            if !nested {
                folders.push(folder.clone());
            }
        }
        if workflows {
            found.insert(Ecosystem::GithubActions, vec!["/".to_owned()]);
        }
        found
    }
}

/// Un `dependabot.yml` adecuado a lo detectado, para copiar.
#[must_use]
pub fn dependabot_yml(ecosystems: &BTreeMap<Ecosystem, Vec<String>>) -> String {
    let mut out = String::from("version: 2\nupdates:\n");
    for (ecosystem, folders) in ecosystems {
        out.push_str("  - package-ecosystem: ");
        out.push_str(ecosystem.name());
        // Las carpetas vienen de nombres ajenos: entre comillas y sin nada que se salga de ellas.
        let quoted: Vec<String> = folders
            .iter()
            .filter(|folder| {
                !folder
                    .chars()
                    .any(|c| c == '"' || c == '\\' || c.is_control())
            })
            .map(|folder| format!("\"{folder}\""))
            .collect();
        match quoted.as_slice() {
            [only] => {
                out.push_str("\n    directory: ");
                out.push_str(only);
            }
            several => {
                out.push_str("\n    directories: [");
                out.push_str(&several.join(", "));
                out.push(']');
            }
        }
        out.push_str(
            "\n    schedule:\n      interval: weekly\n    open-pull-requests-limit: 3\n    groups:\n      \
             minor-and-patch:\n        update-types: [minor, patch]\n",
        );
    }
    out
}

/// Lo que interesa de un flujo de GitHub Actions.
#[expect(
    clippy::struct_excessive_bools,
    reason = "cada uno es un hecho suelto del repositorio, no un estado"
)]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkflowFacts {
    pub path: String,
    /// El del contenido: mientras no cambie, no hace falta volver a descargarlo.
    pub sha: String,
    /// `false` si no se pudo leer o entender: lo demás no vale.
    pub readable: bool,
    /// Corre al subir a una rama o en un PR.
    pub checks_changes: bool,
    /// `pull_request_target` que además descarga el código del PR.
    pub runs_untrusted_code: bool,
    /// Acciones que no van fijadas a un commit completo.
    pub unpinned: Vec<String>,
    /// Declara permisos arriba o en todos sus trabajos, sin escritura para todo el flujo ni `write-all`.
    pub limits_permissions: bool,
    pub jobs_without_timeout: Vec<String>,
    pub scans_secrets: bool,
}

/// El `dependabot.yml` que hay.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DependabotFile {
    pub sha: String,
    pub readable: bool,
    pub ecosystems: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Protection {
    Protected,
    Unprotected,
    /// El plan del repositorio no ofrece proteger ramas.
    NotOffered,
    #[default]
    NoPermission,
}

/// Lo que se ha podido ver de los archivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    Read {
        files: RepoFiles,
        workflows: Vec<WorkflowFacts>,
        dependabot: Option<DependabotFile>,
    },
    /// El repositorio no tiene ningún commit.
    Empty,
    NoPermission,
}

/// Lo leído de un repositorio en una auditoría.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditFacts {
    pub checked_at: Timestamp,
    pub contents: Contents,
    pub protection: Protection,
}

/// Todo lo que hace falta para juzgar un repositorio.
#[derive(Debug, Clone, Copy)]
pub struct Evidence<'a> {
    pub repo: &'a Repo,
    /// `None`: aún no auditado.
    pub facts: Option<&'a AuditFacts>,
    /// El propietario tiene un `SECURITY.md` en su repositorio público `.github`, que GitHub aplica a los demás.
    /// `None`: ese repositorio existe y no se ha podido leer.
    pub inherits_security_policy: Option<bool>,
    /// Lo que ya se sabe por la sincronización normal.
    pub dependabot_alerts: Availability<()>,
    pub secret_alerts: Availability<()>,
}

const MAX_DETAIL: usize = 8;

fn detail(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut items: Vec<String> = items.into_iter().collect();
    let extra = items.len().saturating_sub(MAX_DETAIL);
    if extra > 0 {
        items.truncate(MAX_DETAIL);
        items.push(format!("+{extra}"));
    }
    items
}

fn from_alerts(found: Availability<()>) -> Outcome {
    match found {
        Availability::Known(()) => Outcome::Pass,
        Availability::Unavailable => Outcome::Fail,
        Availability::NoPermission => Outcome::Unknown(UnknownReason::NoPermission),
        Availability::NotSynced => Outcome::Unknown(UnknownReason::NotChecked),
    }
}

/// Falla si algún flujo legible incumple; sin fallos pero con alguno ilegible, no se sabe.
fn over_workflows(
    workflows: &[WorkflowFacts],
    broken: impl Fn(&WorkflowFacts) -> Vec<String>,
) -> (Outcome, Vec<String>) {
    let found = detail(
        workflows
            .iter()
            .filter(|workflow| workflow.readable)
            .flat_map(|workflow| {
                let file = workflow.path.rsplit('/').next().unwrap_or_default();
                broken(workflow).into_iter().map(move |what| {
                    if what.is_empty() {
                        file.to_owned()
                    } else {
                        format!("{what} ({file})")
                    }
                })
            }),
    );
    let outcome = if !found.is_empty() {
        Outcome::Fail
    } else if workflows.iter().any(|workflow| !workflow.readable) {
        Outcome::Unknown(UnknownReason::Incomplete)
    } else {
        Outcome::Pass
    };
    (outcome, found)
}

/// Pasa si algún flujo lo hace.
fn any_workflow(
    workflows: &[WorkflowFacts],
    partial: bool,
    does: impl Fn(&WorkflowFacts) -> bool,
) -> Outcome {
    if workflows
        .iter()
        .any(|workflow| workflow.readable && does(workflow))
    {
        Outcome::Pass
    } else if workflows.iter().any(|workflow| !workflow.readable) {
        Outcome::Unknown(UnknownReason::Incomplete)
    } else {
        present(false, partial)
    }
}

/// Sin verlo todo, no haber encontrado algo no permite decir que la regla no aplica.
fn not_applicable(reason: NaReason, partial: bool) -> Outcome {
    if partial {
        Outcome::Unknown(UnknownReason::Incomplete)
    } else {
        Outcome::NotApplicable(reason)
    }
}

fn present(found: bool, partial: bool) -> Outcome {
    match (found, partial) {
        (true, _) => Outcome::Pass,
        (false, false) => Outcome::Fail,
        (false, true) => Outcome::Unknown(UnknownReason::Incomplete),
    }
}

/// Lo que no depende de leer archivos; `None` en las demás reglas.
fn from_settings(rule: AuditRule, evidence: &Evidence<'_>) -> Option<Outcome> {
    let public = evidence.repo.visibility == Visibility::Public;
    match rule {
        AuditRule::DependabotAlerts => Some(from_alerts(evidence.dependabot_alerts)),
        // En un privado sin plan de pago GitHub no lo ofrece, y no se distingue de tenerlo apagado.
        AuditRule::SecretScanning => Some(match evidence.secret_alerts {
            Availability::Unavailable if !public => Outcome::Unknown(UnknownReason::Plan),
            found => from_alerts(found),
        }),
        AuditRule::BranchProtection => Some(match evidence.facts.map(|facts| facts.protection) {
            None => Outcome::Unknown(UnknownReason::NotChecked),
            Some(Protection::Protected) => Outcome::Pass,
            Some(Protection::Unprotected) => Outcome::Fail,
            Some(Protection::NotOffered) => Outcome::Unknown(UnknownReason::Plan),
            Some(Protection::NoPermission) => Outcome::Unknown(UnknownReason::NoPermission),
        }),
        _ => None,
    }
}

fn dependabot_config(
    files: &RepoFiles,
    workflows: &[WorkflowFacts],
    dependabot: Option<&DependabotFile>,
) -> (Outcome, Vec<String>) {
    let plain = |outcome| (outcome, Vec::new());
    let needed = files.ecosystems(!workflows.is_empty());
    if needed.is_empty() {
        return plain(not_applicable(NaReason::NoDependencies, files.partial));
    }
    let covered = match dependabot {
        // El archivo que no se ha visto puede existir.
        None if files.partial => return plain(Outcome::Unknown(UnknownReason::Incomplete)),
        None => BTreeSet::new(),
        Some(file) if !file.readable => {
            return plain(Outcome::Unknown(UnknownReason::Incomplete));
        }
        Some(file) => file.ecosystems.clone(),
    };
    let missing = detail(
        needed
            .keys()
            .map(|ecosystem| ecosystem.name().to_owned())
            .filter(|name| !covered.contains(name)),
    );
    let outcome = if missing.is_empty() {
        present(!files.partial, files.partial)
    } else {
        Outcome::Fail
    };
    (outcome, missing)
}

fn lockfile(files: &RepoFiles) -> (Outcome, Vec<String>) {
    let needed: Vec<Ecosystem> = files
        .ecosystems(false)
        .into_keys()
        .filter(|ecosystem| ecosystem.has_lockfile())
        .collect();
    if needed.is_empty() {
        let outcome = not_applicable(NaReason::NoDependencies, files.partial);
        return (outcome, Vec::new());
    }
    let missing = detail(
        needed
            .iter()
            .filter(|ecosystem| !files.lockfiles.contains(ecosystem))
            .map(|ecosystem| ecosystem.name().to_owned()),
    );
    let outcome = present(missing.is_empty(), files.partial);
    // Sin verlo todo, el archivo que «falta» puede estar.
    let detail = if outcome == Outcome::Fail {
        missing
    } else {
        Vec::new()
    };
    (outcome, detail)
}

/// Lo que se juzga con la lista de archivos y los flujos.
fn from_files(
    rule: AuditRule,
    files: &RepoFiles,
    workflows: &[WorkflowFacts],
    dependabot: Option<&DependabotFile>,
    inherits: Option<bool>,
) -> (Outcome, Vec<String>) {
    let plain = |outcome| (outcome, Vec::new());
    let without_workflows = plain(not_applicable(NaReason::NoWorkflows, files.partial));
    match rule {
        AuditRule::NoEnvFiles if !files.env_files.is_empty() => {
            (Outcome::Fail, detail(files.env_files.iter().cloned()))
        }
        AuditRule::NoEnvFiles => plain(present(!files.partial, files.partial)),
        AuditRule::CiPresent => plain(any_workflow(workflows, files.partial, |w| w.checks_changes)),
        AuditRule::SafePullRequestTarget
        | AuditRule::PinnedActions
        | AuditRule::WorkflowPermissions
        | AuditRule::JobTimeouts
        | AuditRule::SecretScanInCi
            if workflows.is_empty() =>
        {
            without_workflows
        }
        AuditRule::SafePullRequestTarget => over_workflows(workflows, |w| {
            w.runs_untrusted_code
                .then(String::new)
                .into_iter()
                .collect()
        }),
        AuditRule::PinnedActions => over_workflows(workflows, |w| w.unpinned.clone()),
        AuditRule::WorkflowPermissions => over_workflows(workflows, |w| {
            (!w.limits_permissions)
                .then(String::new)
                .into_iter()
                .collect()
        }),
        AuditRule::JobTimeouts => over_workflows(workflows, |w| w.jobs_without_timeout.clone()),
        AuditRule::SecretScanInCi => {
            plain(any_workflow(workflows, files.partial, |w| w.scans_secrets))
        }
        AuditRule::DependabotConfig => dependabot_config(files, workflows, dependabot),
        AuditRule::Lockfile => lockfile(files),
        AuditRule::Gitignore => plain(present(files.gitignore, files.partial)),
        AuditRule::SecurityPolicy => {
            let found = files.security_policy || inherits == Some(true);
            plain(present(found, files.partial || inherits.is_none()))
        }
        AuditRule::License => plain(present(files.license, files.partial)),
        AuditRule::Readme => plain(present(files.readme, files.partial)),
        // Ya resueltas arriba.
        AuditRule::DependabotAlerts | AuditRule::SecretScanning | AuditRule::BranchProtection => {
            plain(Outcome::Unknown(UnknownReason::NotChecked))
        }
    }
}

fn judge(rule: AuditRule, evidence: &Evidence<'_>) -> (Outcome, Vec<String>) {
    let plain = |outcome| (outcome, Vec::new());
    let repo = evidence.repo;
    if repo.archived {
        return plain(Outcome::NotApplicable(NaReason::Archived));
    }
    if repo.fork {
        return plain(Outcome::NotApplicable(NaReason::Fork));
    }
    let facts = evidence.facts;
    let contents = facts.map(|facts| &facts.contents);
    if matches!(contents, Some(Contents::Empty)) {
        return plain(Outcome::NotApplicable(NaReason::Empty));
    }
    let public = repo.visibility == Visibility::Public;
    if !public && matches!(rule, AuditRule::License | AuditRule::SecurityPolicy) {
        return plain(Outcome::NotApplicable(NaReason::NotPublic));
    }
    let no_code = matches!(
        contents,
        Some(Contents::Read { files, .. }) if !files.has_code && !files.partial
    );
    let needs_code = !matches!(
        rule,
        AuditRule::Readme | AuditRule::License | AuditRule::SecurityPolicy | AuditRule::NoEnvFiles
    );
    if no_code && needs_code {
        return plain(Outcome::NotApplicable(NaReason::NoCode));
    }
    if let Some(outcome) = from_settings(rule, evidence) {
        return plain(outcome);
    }
    let (files, workflows, dependabot) = match contents {
        None => return plain(Outcome::Unknown(UnknownReason::NotChecked)),
        Some(Contents::Read {
            files,
            workflows,
            dependabot,
        }) => (files, workflows, dependabot),
        Some(Contents::Empty) => return plain(Outcome::NotApplicable(NaReason::Empty)),
        Some(Contents::NoPermission) => {
            return plain(Outcome::Unknown(UnknownReason::NoPermission));
        }
    };
    let inherits = evidence.inherits_security_policy;
    from_files(rule, files, workflows, dependabot.as_ref(), inherits)
}

/// Las reglas activas, en el orden de lo que más protege: primero las importantes.
#[must_use]
pub fn evaluate(evidence: &Evidence<'_>, settings: &RuleSettings) -> Vec<Check> {
    let mut checks: Vec<Check> = AuditRule::ALL
        .into_iter()
        .filter_map(|rule| {
            let level = settings.level(rule);
            (level != RuleLevel::Off).then(|| {
                let (outcome, detail) = judge(rule, evidence);
                Check {
                    rule,
                    level,
                    outcome,
                    detail,
                }
            })
        })
        .collect();
    checks.sort_by_key(|check| (check.level, check.rule));
    checks
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod tests;
