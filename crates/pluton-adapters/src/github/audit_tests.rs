//! El auditor contra un servidor falso: qué pide, cuántas veces y cómo entiende cada respuesta.

use pluton_application::ports::{AuditReading, AuditSource, FetchError};
use pluton_domain::audit::{AuditFacts, Contents, Protection};
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use secrecy::SecretString;
use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{Config, GitHubClient};

const BASE: &str = "/repos/example-user/example-tool";

fn client(server: &MockServer) -> GitHubClient {
    GitHubClient::with(Config {
        base: Box::leak(server.uri().into_boxed_str()),
        insecure: true,
        ..Config::default()
    })
    .unwrap()
}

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

async fn audit(
    client: &GitHubClient,
    known: Option<&AuditFacts>,
) -> Result<AuditReading, FetchError> {
    client
        .audit(&repo(), known, &SecretString::from("fake-token"))
        .await
}

async fn get(server: &MockServer, at: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(format!("{BASE}{at}")))
        .respond_with(response)
        .mount(server)
        .await;
}

fn ok(body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn refused(status: u16, message: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "message": message }))
}

fn tree(entries: &[(&str, &str, &str)], truncated: bool) -> ResponseTemplate {
    let entries: Vec<Value> = entries
        .iter()
        .map(|(path, kind, sha)| json!({ "path": path, "type": kind, "sha": sha }))
        .collect();
    ok(&json!({ "tree": entries, "truncated": truncated }))
}

const FILES: [(&str, &str, &str); 4] = [
    ("README.md", "blob", "r"),
    (".github/workflows", "tree", "t"),
    (".github/workflows/ci.yml", "blob", "w1"),
    (".github/dependabot.yml", "blob", "d1"),
];

async fn serve_healthy(server: &MockServer) {
    get(server, "/git/trees/main", tree(&FILES, false)).await;
    get(
        server,
        "/git/blobs/w1",
        ResponseTemplate::new(200).set_body_string("on: push\njobs:\n  a:\n    steps: []\n"),
    )
    .await;
    get(
        server,
        "/git/blobs/d1",
        ResponseTemplate::new(200).set_body_string("updates:\n  - package-ecosystem: cargo\n"),
    )
    .await;
    get(server, "/branches/main", ok(&json!({ "protected": true }))).await;
}

async fn sent(server: &MockServer) -> Vec<String> {
    let requests = server.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| request.method.as_str() == "GET")
    );
    requests
        .iter()
        .map(|request| request.url.path().trim_start_matches(BASE).to_owned())
        .collect()
}

#[tokio::test]
async fn unchanged_files_are_not_downloaded_again() {
    let server = MockServer::start().await;
    serve_healthy(&server).await;
    let client = client(&server);

    let first = audit(&client, None).await.unwrap();

    assert_eq!(first.protection, Protection::Protected);
    let Contents::Read {
        ref files,
        ref workflows,
        ref dependabot,
    } = first.contents
    else {
        panic!("{first:?}");
    };
    assert!(files.readme && workflows[0].readable && workflows[0].checks_changes);
    assert!(dependabot.as_ref().unwrap().ecosystems.contains("cargo"));
    // Protegida a la manera clásica: no se piden las reglas.
    assert_eq!(
        sent(&server).await,
        [
            "/git/trees/main",
            "/git/blobs/w1",
            "/git/blobs/d1",
            "/branches/main"
        ]
    );

    server.reset().await;
    serve_healthy(&server).await;
    let known = AuditFacts {
        checked_at: Timestamp(0),
        contents: first.contents.clone(),
        protection: first.protection,
    };
    assert_eq!(audit(&client, Some(&known)).await.unwrap(), first);
    assert_eq!(sent(&server).await, ["/git/trees/main", "/branches/main"]);
}

#[tokio::test]
async fn rulesets_protect_without_classic_protection() {
    for (rules, expected) in [
        (json!([{ "type": "pull_request" }]), Protection::Protected),
        (json!([{ "type": "creation" }]), Protection::Unprotected),
        (json!([]), Protection::Unprotected),
    ] {
        let server = MockServer::start().await;
        get(&server, "/git/trees/main", tree(&[], false)).await;
        get(
            &server,
            "/branches/main",
            ok(&json!({ "protected": false })),
        )
        .await;
        get(&server, "/rules/branches/main", ok(&rules)).await;

        let reading = audit(&client(&server), None).await.unwrap();

        assert_eq!(reading.protection, expected, "{rules}");
    }
}

#[tokio::test]
async fn a_plan_without_rules_and_a_missing_permission_are_told_apart() {
    let upgrade = "Upgrade to GitHub Pro or make this repository public to enable this feature.";
    let forbidden = "Resource not accessible by personal access token";
    for (branch, rules, expected) in [
        (
            ok(&json!({ "protected": false })),
            refused(403, upgrade),
            Protection::NotOffered,
        ),
        (
            refused(403, forbidden),
            ok(&json!([])),
            Protection::NoPermission,
        ),
        (
            refused(403, forbidden),
            refused(403, forbidden),
            Protection::NoPermission,
        ),
    ] {
        let server = MockServer::start().await;
        get(&server, "/git/trees/main", refused(403, forbidden)).await;
        get(&server, "/branches/main", branch).await;
        get(&server, "/rules/branches/main", rules).await;

        let reading = audit(&client(&server), None).await.unwrap();

        assert_eq!(reading.contents, Contents::NoPermission);
        assert_eq!(reading.protection, expected);
    }
}

#[tokio::test]
async fn an_empty_repo_costs_one_request() {
    let server = MockServer::start().await;
    get(
        &server,
        "/git/trees/main",
        refused(409, "Git Repository is empty."),
    )
    .await;

    let reading = audit(&client(&server), None).await.unwrap();

    assert_eq!(reading.contents, Contents::Empty);
    assert_eq!(sent(&server).await.len(), 1);
}

#[tokio::test]
async fn a_truncated_tree_is_marked_as_partial_and_still_reads_github_folder() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{BASE}/git/trees/main")))
        .and(query_param("recursive", "1"))
        .respond_with(tree(&[("a", "blob", "a")], true))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{BASE}/git/trees/main")))
        .and(query_param_is_missing("recursive"))
        .respond_with(tree(&[(".github", "tree", "gh")], false))
        .mount(&server)
        .await;
    get(
        &server,
        "/git/trees/gh",
        tree(&[("workflows/ci.yml", "blob", "w1")], false),
    )
    .await;
    get(
        &server,
        "/git/blobs/w1",
        ResponseTemplate::new(200).set_body_string("x".repeat(300 * 1024)),
    )
    .await;
    get(&server, "/branches/main", ok(&json!({ "protected": true }))).await;

    let reading = audit(&client(&server), None).await.unwrap();

    let Contents::Read {
        files, workflows, ..
    } = reading.contents
    else {
        panic!("not read");
    };
    assert!(files.partial);
    // Demasiado grande: no se juzga.
    assert_eq!(workflows.len(), 1);
    assert!(!workflows[0].readable);
}

#[tokio::test]
async fn a_rate_limit_is_an_error_so_nothing_is_stored() {
    let server = MockServer::start().await;
    get(
        &server,
        "/git/trees/main",
        refused(403, "API rate limit exceeded").insert_header("x-ratelimit-remaining", "0"),
    )
    .await;

    assert_eq!(
        audit(&client(&server), None).await,
        Err(FetchError::Failed(SyncError::RateLimited))
    );
}

#[tokio::test]
async fn a_branch_that_cannot_be_seen_is_not_taken_as_unprotected() {
    let no = "Resource not accessible by personal access token";
    for (rules, expected) in [
        (json!([]), Protection::NoPermission),
        (json!([{ "type": "creation" }]), Protection::NoPermission),
        (json!([{ "type": "pull_request" }]), Protection::Protected),
    ] {
        let server = MockServer::start().await;
        get(&server, "/git/trees/main", tree(&FILES[..1], false)).await;
        get(&server, "/branches/main", refused(403, no)).await;
        get(&server, "/rules/branches/main", ok(&rules)).await;

        let reading = audit(&client(&server), None).await.unwrap();

        assert_eq!(reading.protection, expected, "{rules}");
    }
}

#[tokio::test]
async fn a_rejected_file_is_unknown_and_is_not_downloaded_again() {
    let server = MockServer::start().await;
    get(&server, "/git/trees/main", tree(&FILES, false)).await;
    for sha in ["w1", "d1"] {
        get(
            &server,
            &format!("/git/blobs/{sha}"),
            ResponseTemplate::new(200).set_body_string("- ".repeat(100_000)),
        )
        .await;
    }
    get(&server, "/branches/main", ok(&json!({ "protected": true }))).await;
    let client = client(&server);

    let first = audit(&client, None).await.unwrap();

    let Contents::Read {
        ref workflows,
        ref dependabot,
        ..
    } = first.contents
    else {
        panic!("{first:?}");
    };
    assert!(!workflows[0].readable && workflows[0].sha == "w1");
    let dependabot = dependabot.as_ref().unwrap();
    assert!(!dependabot.readable && dependabot.sha == "d1");

    let known = AuditFacts {
        checked_at: Timestamp(0),
        contents: first.contents.clone(),
        protection: first.protection,
    };
    let second = audit(&client, Some(&known)).await.unwrap();

    assert_eq!(second.contents, first.contents);
    let blobs = sent(&server)
        .await
        .into_iter()
        .filter(|path| path.starts_with("/git/blobs/"))
        .count();
    assert_eq!(blobs, 2);
}
