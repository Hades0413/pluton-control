//! Lo leído por el auditor, como JSON. Aparte del dominio, que no sabe de formatos.

use std::collections::BTreeSet;

use pluton_domain::audit::{
    AuditFacts, Contents, DependabotFile, Ecosystem, Protection, RepoFiles, WorkflowFacts,
};
use pluton_domain::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Record {
    protection: String,
    /// `read`, `empty` o `forbidden`.
    contents: String,
    #[serde(default)]
    files: FileFacts,
    #[serde(default)]
    workflows: Vec<Workflow>,
    #[serde(default)]
    dependabot: Option<Dependabot>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "el mismo registro que el dominio"
)]
#[derive(Serialize, Deserialize, Default)]
struct FileFacts {
    readme: bool,
    license: bool,
    gitignore: bool,
    security_policy: bool,
    env_files: BTreeSet<String>,
    has_code: bool,
    manifests: Vec<(String, String)>,
    lockfiles: Vec<String>,
    partial: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "el mismo registro que el dominio"
)]
#[derive(Serialize, Deserialize)]
struct Workflow {
    path: String,
    sha: String,
    readable: bool,
    checks_changes: bool,
    runs_untrusted_code: bool,
    unpinned: Vec<String>,
    limits_permissions: bool,
    jobs_without_timeout: Vec<String>,
    scans_secrets: bool,
}

#[derive(Serialize, Deserialize)]
struct Dependabot {
    sha: String,
    readable: bool,
    ecosystems: BTreeSet<String>,
}

fn protection_code(protection: Protection) -> &'static str {
    match protection {
        Protection::Protected => "protected",
        Protection::Unprotected => "unprotected",
        Protection::NotOffered => "notOffered",
        Protection::NoPermission => "forbidden",
    }
}

fn files_record(files: &RepoFiles) -> FileFacts {
    FileFacts {
        readme: files.readme,
        license: files.license,
        gitignore: files.gitignore,
        security_policy: files.security_policy,
        env_files: files.env_files.clone(),
        has_code: files.has_code,
        manifests: files
            .manifests
            .iter()
            .map(|(ecosystem, folder)| (ecosystem.name().to_owned(), folder.clone()))
            .collect(),
        lockfiles: files
            .lockfiles
            .iter()
            .map(|ecosystem| ecosystem.name().to_owned())
            .collect(),
        partial: files.partial,
    }
}

pub(super) fn encode(facts: &AuditFacts) -> String {
    let mut record = Record {
        protection: protection_code(facts.protection).to_owned(),
        contents: "read".to_owned(),
        files: FileFacts::default(),
        workflows: Vec::new(),
        dependabot: None,
    };
    match &facts.contents {
        Contents::Empty => "empty".clone_into(&mut record.contents),
        Contents::NoPermission => "forbidden".clone_into(&mut record.contents),
        Contents::Read {
            files,
            workflows,
            dependabot,
        } => {
            record.files = files_record(files);
            record.workflows = workflows
                .iter()
                .map(|each| Workflow {
                    path: each.path.clone(),
                    sha: each.sha.clone(),
                    readable: each.readable,
                    checks_changes: each.checks_changes,
                    runs_untrusted_code: each.runs_untrusted_code,
                    unpinned: each.unpinned.clone(),
                    limits_permissions: each.limits_permissions,
                    jobs_without_timeout: each.jobs_without_timeout.clone(),
                    scans_secrets: each.scans_secrets,
                })
                .collect();
            record.dependabot = dependabot.as_ref().map(|file| Dependabot {
                sha: file.sha.clone(),
                readable: file.readable,
                ecosystems: file.ecosystems.clone(),
            });
        }
    }
    // Solo cadenas y booleanos: no puede fallar.
    serde_json::to_string(&record).unwrap_or_default()
}

pub(super) fn decode(text: &str, checked_at: Timestamp) -> Option<AuditFacts> {
    let record: Record = serde_json::from_str(text).ok()?;
    let protection = [
        Protection::Protected,
        Protection::Unprotected,
        Protection::NotOffered,
        Protection::NoPermission,
    ]
    .into_iter()
    .find(|&each| protection_code(each) == record.protection)?;
    let contents = match record.contents.as_str() {
        "empty" => Contents::Empty,
        "forbidden" => Contents::NoPermission,
        "read" => {
            let files = record.files;
            Contents::Read {
                files: RepoFiles {
                    readme: files.readme,
                    license: files.license,
                    gitignore: files.gitignore,
                    security_policy: files.security_policy,
                    env_files: files.env_files,
                    has_code: files.has_code,
                    manifests: files
                        .manifests
                        .into_iter()
                        .filter_map(|(name, folder)| Some((Ecosystem::from_name(&name)?, folder)))
                        .collect(),
                    lockfiles: files
                        .lockfiles
                        .iter()
                        .filter_map(|name| Ecosystem::from_name(name))
                        .collect(),
                    partial: files.partial,
                },
                workflows: record
                    .workflows
                    .into_iter()
                    .map(|each| WorkflowFacts {
                        path: each.path,
                        sha: each.sha,
                        readable: each.readable,
                        checks_changes: each.checks_changes,
                        runs_untrusted_code: each.runs_untrusted_code,
                        unpinned: each.unpinned,
                        limits_permissions: each.limits_permissions,
                        jobs_without_timeout: each.jobs_without_timeout,
                        scans_secrets: each.scans_secrets,
                    })
                    .collect(),
                dependabot: record.dependabot.map(|file| DependabotFile {
                    sha: file.sha,
                    readable: file.readable,
                    ecosystems: file.ecosystems,
                }),
            }
        }
        _ => return None,
    };
    Some(AuditFacts {
        checked_at,
        contents,
        protection,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pluton_domain::audit::{
        AuditFacts, Contents, DependabotFile, Protection, RepoFiles, WorkflowFacts,
    };
    use pluton_domain::time::Timestamp;

    use super::{decode, encode};

    #[test]
    fn everything_that_is_read_survives_the_round_trip() {
        let mut files = RepoFiles::default();
        for path in ["README.md", "Cargo.toml", "Cargo.lock", ".env", "LICENSE"] {
            files.add(path);
        }
        files.partial = true;
        let read = Contents::Read {
            files,
            workflows: vec![WorkflowFacts {
                path: ".github/workflows/ci.yml".to_owned(),
                sha: "abc".to_owned(),
                readable: true,
                checks_changes: true,
                runs_untrusted_code: true,
                unpinned: vec!["example/a@v1".to_owned()],
                limits_permissions: true,
                jobs_without_timeout: vec!["b".to_owned()],
                scans_secrets: true,
            }],
            dependabot: Some(DependabotFile {
                sha: "def".to_owned(),
                readable: true,
                ecosystems: BTreeSet::from(["cargo".to_owned()]),
            }),
        };
        for contents in [read, Contents::Empty, Contents::NoPermission] {
            let facts = AuditFacts {
                checked_at: Timestamp(7),
                contents,
                protection: Protection::NotOffered,
            };
            assert_eq!(decode(&encode(&facts), Timestamp(7)), Some(facts));
        }
        assert_eq!(decode("{}", Timestamp(0)), None);
    }
}
