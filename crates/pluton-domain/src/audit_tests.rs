use std::collections::{BTreeMap, BTreeSet};

use super::{
    AuditFacts, AuditRule, Check, Contents, DependabotFile, Ecosystem, Evidence, NaReason, Outcome,
    Protection, RepoFiles, RuleLevel, RuleSettings, UnknownReason, WorkflowFacts, dependabot_yml,
    evaluate,
};
use crate::access::Availability;
use crate::id::{AccountId, RepoId};
use crate::repo::{Repo, Visibility};
use crate::time::Timestamp;

fn repo() -> Repo {
    Repo {
        id: RepoId(1),
        account_id: AccountId(1),
        owner: "example-user".to_owned(),
        name: "example-tool".to_owned(),
        visibility: Visibility::Public,
        default_branch: "main".to_owned(),
        archived: false,
        fork: false,
        last_activity: None,
    }
}

const HEALTHY: [&str; 8] = [
    "README.md",
    "LICENSE",
    "SECURITY.md",
    ".gitignore",
    "Cargo.toml",
    "Cargo.lock",
    "src/main.rs",
    ".env.example",
];

fn files(paths: &[&str]) -> RepoFiles {
    let mut files = RepoFiles::default();
    for path in paths {
        files.add(path);
    }
    files
}

fn workflow() -> WorkflowFacts {
    WorkflowFacts {
        path: ".github/workflows/ci.yml".to_owned(),
        sha: "a".to_owned(),
        readable: true,
        checks_changes: true,
        limits_permissions: true,
        scans_secrets: true,
        ..WorkflowFacts::default()
    }
}

/// Todo en orden; cada prueba rompe una cosa.
struct Case {
    repo: Repo,
    files: RepoFiles,
    workflows: Vec<WorkflowFacts>,
    dependabot: Option<DependabotFile>,
    protection: Protection,
    inherits: Option<bool>,
    alerts: Availability<()>,
    secrets: Availability<()>,
}

impl Case {
    fn healthy() -> Self {
        Self {
            repo: repo(),
            files: files(&HEALTHY),
            workflows: vec![workflow()],
            dependabot: Some(DependabotFile {
                sha: "b".to_owned(),
                readable: true,
                ecosystems: BTreeSet::from(["cargo".to_owned(), "github-actions".to_owned()]),
            }),
            protection: Protection::Protected,
            inherits: Some(false),
            alerts: Availability::Known(()),
            secrets: Availability::Known(()),
        }
    }

    fn checks(&self) -> Vec<Check> {
        let facts = AuditFacts {
            checked_at: Timestamp(0),
            contents: Contents::Read {
                files: self.files.clone(),
                workflows: self.workflows.clone(),
                dependabot: self.dependabot.clone(),
            },
            protection: self.protection,
        };
        evaluate(
            &Evidence {
                repo: &self.repo,
                facts: Some(&facts),
                inherits_security_policy: self.inherits,
                dependabot_alerts: self.alerts,
                secret_alerts: self.secrets,
            },
            &RuleSettings::default(),
        )
    }

    fn outcome(&self, rule: AuditRule) -> Outcome {
        self.checks()
            .into_iter()
            .find(|check| check.rule == rule)
            .unwrap()
            .outcome
    }

    fn detail(&self, rule: AuditRule) -> Vec<String> {
        self.checks()
            .into_iter()
            .find(|check| check.rule == rule)
            .unwrap()
            .detail
    }

    /// La única regla que falla.
    fn only_fails(&self, rule: AuditRule) {
        let failing: Vec<AuditRule> = self
            .checks()
            .into_iter()
            .filter(|check| check.outcome == Outcome::Fail)
            .map(|check| check.rule)
            .collect();
        assert_eq!(failing, [rule]);
    }
}

#[test]
fn a_repo_that_follows_the_standard_passes_every_rule() {
    let checks = Case::healthy().checks();

    assert_eq!(checks.len(), AuditRule::ALL.len());
    for check in checks {
        assert_eq!(check.outcome, Outcome::Pass, "{:?}", check.rule);
    }
}

#[test]
fn secret_scanning_off_fails_on_public_and_is_unknown_on_private() {
    let mut case = Case::healthy();
    case.secrets = Availability::Unavailable;
    case.only_fails(AuditRule::SecretScanning);

    case.repo.visibility = Visibility::Private;
    assert_eq!(
        case.outcome(AuditRule::SecretScanning),
        Outcome::Unknown(UnknownReason::Plan)
    );
}

#[test]
fn dependabot_alerts_off_fails_and_without_permission_is_unknown() {
    let mut case = Case::healthy();
    case.alerts = Availability::Unavailable;
    case.only_fails(AuditRule::DependabotAlerts);

    for (found, reason) in [
        (Availability::NoPermission, UnknownReason::NoPermission),
        (Availability::NotSynced, UnknownReason::NotChecked),
    ] {
        case.alerts = found;
        assert_eq!(
            case.outcome(AuditRule::DependabotAlerts),
            Outcome::Unknown(reason)
        );
    }
}

#[test]
fn an_unprotected_main_branch_fails_and_a_plan_without_rules_is_unknown() {
    let mut case = Case::healthy();
    case.protection = Protection::Unprotected;
    case.only_fails(AuditRule::BranchProtection);

    case.protection = Protection::NotOffered;
    assert_eq!(
        case.outcome(AuditRule::BranchProtection),
        Outcome::Unknown(UnknownReason::Plan)
    );
    case.protection = Protection::NoPermission;
    assert_eq!(
        case.outcome(AuditRule::BranchProtection),
        Outcome::Unknown(UnknownReason::NoPermission)
    );
}

#[test]
fn a_committed_env_file_fails_but_the_example_does_not() {
    let mut case = Case::healthy();
    case.files.add("deploy/.env.production");

    case.only_fails(AuditRule::NoEnvFiles);
    assert_eq!(
        case.detail(AuditRule::NoEnvFiles),
        ["deploy/.env.production"]
    );
}

#[test]
fn code_of_a_pull_request_run_with_the_repo_permissions_fails() {
    let mut case = Case::healthy();
    case.workflows[0].runs_untrusted_code = true;

    case.only_fails(AuditRule::SafePullRequestTarget);
    assert_eq!(case.detail(AuditRule::SafePullRequestTarget), ["ci.yml"]);
}

#[test]
fn an_action_not_pinned_to_a_commit_fails_and_is_named() {
    let mut case = Case::healthy();
    case.workflows[0].unpinned = vec!["example/action@v1".to_owned()];

    case.only_fails(AuditRule::PinnedActions);
    assert_eq!(
        case.detail(AuditRule::PinnedActions),
        ["example/action@v1 (ci.yml)"]
    );
}

#[test]
fn a_workflow_without_limited_permissions_fails() {
    let mut case = Case::healthy();
    case.workflows[0].limits_permissions = false;

    case.only_fails(AuditRule::WorkflowPermissions);
}

#[test]
fn without_a_workflow_on_changes_there_is_no_ci() {
    let mut case = Case::healthy();
    case.workflows[0].checks_changes = false;
    case.only_fails(AuditRule::CiPresent);

    case.workflows.clear();
    case.dependabot
        .as_mut()
        .unwrap()
        .ecosystems
        .remove("github-actions");
    case.only_fails(AuditRule::CiPresent);
    assert_eq!(
        case.outcome(AuditRule::PinnedActions),
        Outcome::NotApplicable(NaReason::NoWorkflows)
    );
}

#[test]
fn a_ci_without_a_secret_scan_fails_that_rule() {
    let mut case = Case::healthy();
    case.workflows[0].scans_secrets = false;

    case.only_fails(AuditRule::SecretScanInCi);
}

#[test]
fn dependabot_must_cover_every_ecosystem_found() {
    let mut case = Case::healthy();
    case.files.add("web/package.json");
    case.files.add("web/pnpm-lock.yaml");

    case.only_fails(AuditRule::DependabotConfig);
    assert_eq!(case.detail(AuditRule::DependabotConfig), ["npm"]);

    case.dependabot = None;
    assert_eq!(
        case.detail(AuditRule::DependabotConfig),
        ["cargo", "npm", "github-actions"]
    );
}

#[test]
fn a_manifest_without_its_lockfile_fails() {
    let mut case = Case::healthy();
    case.files = files(&[
        "README.md",
        "LICENSE",
        "SECURITY.md",
        ".gitignore",
        "Cargo.toml",
    ]);

    case.only_fails(AuditRule::Lockfile);
    assert_eq!(case.detail(AuditRule::Lockfile), ["cargo"]);
}

#[test]
fn a_missing_gitignore_fails() {
    let mut case = Case::healthy();
    case.files.gitignore = false;

    case.only_fails(AuditRule::Gitignore);
}

#[test]
fn a_public_repo_needs_a_security_policy_of_its_own_or_of_its_owner() {
    let mut case = Case::healthy();
    case.files.security_policy = false;
    case.only_fails(AuditRule::SecurityPolicy);

    case.inherits = Some(true);
    assert_eq!(case.outcome(AuditRule::SecurityPolicy), Outcome::Pass);
    case.inherits = Some(false);
    case.repo.visibility = Visibility::Private;
    assert_eq!(
        case.outcome(AuditRule::SecurityPolicy),
        Outcome::NotApplicable(NaReason::NotPublic)
    );
}

#[test]
fn a_public_repo_needs_a_license() {
    let mut case = Case::healthy();
    case.files.license = false;
    case.only_fails(AuditRule::License);

    case.repo.visibility = Visibility::Internal;
    assert_eq!(
        case.outcome(AuditRule::License),
        Outcome::NotApplicable(NaReason::NotPublic)
    );
}

#[test]
fn a_job_without_a_time_limit_fails() {
    let mut case = Case::healthy();
    case.workflows[0].jobs_without_timeout = vec!["build".to_owned()];

    case.only_fails(AuditRule::JobTimeouts);
}

#[test]
fn a_missing_readme_fails() {
    let mut case = Case::healthy();
    case.files.readme = false;

    case.only_fails(AuditRule::Readme);
}

#[test]
fn archived_forks_and_empty_repos_are_not_judged() {
    let mut case = Case::healthy();
    case.alerts = Availability::Unavailable;
    for (archived, fork, reason) in [
        (true, false, NaReason::Archived),
        (false, true, NaReason::Fork),
    ] {
        case.repo.archived = archived;
        case.repo.fork = fork;
        assert!(
            case.checks()
                .iter()
                .all(|check| check.outcome == Outcome::NotApplicable(reason))
        );
    }
    let facts = AuditFacts {
        checked_at: Timestamp(0),
        contents: Contents::Empty,
        protection: Protection::Unprotected,
    };
    let checks = evaluate(
        &Evidence {
            repo: &repo(),
            facts: Some(&facts),
            inherits_security_policy: Some(false),
            dependabot_alerts: Availability::Unavailable,
            secret_alerts: Availability::Unavailable,
        },
        &RuleSettings::default(),
    );
    assert!(
        checks
            .iter()
            .all(|check| check.outcome == Outcome::NotApplicable(NaReason::Empty))
    );
}

#[test]
fn a_repo_with_only_documents_is_not_asked_for_ci() {
    let mut case = Case::healthy();
    case.files = files(&["README.md", "docs/guide.md", "LICENSE", "SECURITY.md"]);
    case.workflows.clear();

    for rule in [
        AuditRule::CiPresent,
        AuditRule::BranchProtection,
        AuditRule::Gitignore,
    ] {
        assert_eq!(case.outcome(rule), Outcome::NotApplicable(NaReason::NoCode));
    }
    assert_eq!(case.outcome(AuditRule::Readme), Outcome::Pass);
}

#[test]
fn what_was_not_read_is_unknown_never_passed_nor_failed() {
    let checks = evaluate(
        &Evidence {
            repo: &repo(),
            facts: None,
            inherits_security_policy: Some(false),
            dependabot_alerts: Availability::NotSynced,
            secret_alerts: Availability::NoPermission,
        },
        &RuleSettings::default(),
    );
    assert!(
        checks
            .iter()
            .all(|check| matches!(check.outcome, Outcome::Unknown(_)))
    );

    let mut case = Case::healthy();
    case.workflows.push(WorkflowFacts {
        path: ".github/workflows/big.yml".to_owned(),
        ..WorkflowFacts::default()
    });
    assert_eq!(
        case.outcome(AuditRule::PinnedActions),
        Outcome::Unknown(UnknownReason::Incomplete)
    );
    case.files.partial = true;
    assert_eq!(
        case.outcome(AuditRule::NoEnvFiles),
        Outcome::Unknown(UnknownReason::Incomplete)
    );
}

#[test]
fn rules_can_be_turned_off_or_given_another_level() {
    let mut settings = RuleSettings::default();
    settings.set(AuditRule::License, RuleLevel::Important);
    settings.set(AuditRule::SecretScanning, RuleLevel::Off);
    let checks = evaluate(
        &Evidence {
            repo: &repo(),
            facts: None,
            inherits_security_policy: Some(false),
            dependabot_alerts: Availability::NotSynced,
            secret_alerts: Availability::NotSynced,
        },
        &settings,
    );

    assert!(
        checks
            .iter()
            .all(|check| check.rule != AuditRule::SecretScanning)
    );
    let license = checks
        .iter()
        .find(|check| check.rule == AuditRule::License)
        .unwrap();
    assert_eq!(license.level, RuleLevel::Important);
    assert!(checks.is_sorted_by_key(|check| (check.level, check.rule)));
    // Volver al nivel de partida no deja nada guardado.
    settings.set(AuditRule::License, RuleLevel::Recommended);
    assert!(!settings.0.contains_key(&AuditRule::License));
}

#[test]
fn the_offered_dependabot_file_matches_what_was_found() {
    let found = files(&[
        "Cargo.toml",
        "crates/a/Cargo.toml",
        "ui/package.json",
        "ui/node_modules/x/package.json",
        "Dockerfile",
        "tools/Dockerfile",
    ]);
    let yml = dependabot_yml(&found.ecosystems(true));

    assert!(yml.starts_with("version: 2\nupdates:\n"));
    assert!(yml.contains("package-ecosystem: cargo\n    directory: \"/\"\n"));
    assert!(yml.contains("package-ecosystem: npm\n    directory: \"/ui\"\n"));
    assert!(yml.contains("package-ecosystem: docker\n    directories: [\"/\", \"/tools\"]\n"));
    assert!(yml.contains("package-ecosystem: github-actions\n"));
    let odd = BTreeMap::from([(Ecosystem::Npm, vec!["/a\"\n  evil: 1".to_owned()])]);
    assert!(!dependabot_yml(&odd).contains("evil"));
}

#[test]
fn with_a_partial_listing_what_was_not_found_is_unknown() {
    let mut case = Case::healthy();
    case.files = files(&["main.tf"]);
    case.files.partial = true;
    case.workflows.clear();
    case.dependabot = None;

    for rule in [
        AuditRule::NoEnvFiles,
        AuditRule::SafePullRequestTarget,
        AuditRule::PinnedActions,
        AuditRule::WorkflowPermissions,
        AuditRule::CiPresent,
        AuditRule::SecretScanInCi,
        AuditRule::DependabotConfig,
        AuditRule::Lockfile,
        AuditRule::Gitignore,
        AuditRule::SecurityPolicy,
        AuditRule::License,
        AuditRule::JobTimeouts,
        AuditRule::Readme,
    ] {
        assert_eq!(
            case.outcome(rule),
            Outcome::Unknown(UnknownReason::Incomplete),
            "{rule:?}"
        );
    }
}

#[test]
fn with_a_partial_listing_and_no_code_seen_the_repo_is_still_judged() {
    let mut case = Case::healthy();
    case.files = files(&["README.md"]);
    case.files.partial = true;
    case.workflows.clear();
    case.secrets = Availability::Unavailable;
    case.protection = Protection::Unprotected;

    assert_eq!(case.outcome(AuditRule::SecretScanning), Outcome::Fail);
    assert_eq!(case.outcome(AuditRule::BranchProtection), Outcome::Fail);
    assert_eq!(
        case.outcome(AuditRule::Lockfile),
        Outcome::Unknown(UnknownReason::Incomplete)
    );
    assert_eq!(case.detail(AuditRule::Lockfile), Vec::<String>::new());
}

#[test]
fn with_a_partial_listing_what_was_found_still_counts() {
    let mut case = Case::healthy();
    case.files.partial = true;
    case.files.add("web/package.json");
    case.workflows[0].unpinned = vec!["example/action@v1".to_owned()];

    for rule in [AuditRule::Readme, AuditRule::License, AuditRule::CiPresent] {
        assert_eq!(case.outcome(rule), Outcome::Pass, "{rule:?}");
    }
    assert_eq!(case.outcome(AuditRule::PinnedActions), Outcome::Fail);
    // El archivo de Dependabot se ha visto y no cubre lo que se ha visto.
    assert_eq!(case.outcome(AuditRule::DependabotConfig), Outcome::Fail);
}

#[test]
fn an_unlicense_file_is_a_license_and_not_code() {
    let mut case = Case::healthy();
    case.files = files(&["README.md", "UNLICENSE", "SECURITY.md"]);

    assert!(!case.files.has_code);
    assert_eq!(case.outcome(AuditRule::License), Outcome::Pass);
}

#[test]
fn a_real_env_file_fails_in_any_folder_and_the_samples_do_not() {
    for path in [
        "examples/api/.env",
        "node_modules/x/.env",
        "testdata/.env.local",
        "fixtures/prod.env",
    ] {
        let mut case = Case::healthy();
        case.files.add(path);
        assert_eq!(case.detail(AuditRule::NoEnvFiles), [path]);
    }
    let found = files(&[
        "examples/.env.example",
        "examples/.env.sample",
        ".env.template",
        "vendor/x/.env.dist",
    ]);
    assert!(found.env_files.is_empty());
}

#[test]
fn an_owner_repository_that_could_not_be_read_leaves_the_policy_unknown() {
    let mut case = Case::healthy();
    case.files.security_policy = false;
    case.inherits = None;
    assert_eq!(
        case.outcome(AuditRule::SecurityPolicy),
        Outcome::Unknown(UnknownReason::Incomplete)
    );
    case.files.security_policy = true;
    assert_eq!(case.outcome(AuditRule::SecurityPolicy), Outcome::Pass);
}
