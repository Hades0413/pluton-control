//! Contra un servidor local con datos ficticios: lo que se pide al mirar una ejecución y el grafo de ramas.

use std::time::Duration;

use pluton_application::ports::{FetchError, InsightSource};
use pluton_domain::detail::NoCode;
use pluton_domain::diff::{Diff, NoDiff};
use pluton_domain::id::AccountId;
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::insight::WorkflowRead;
use pluton_domain::mask::MASK;
use pluton_domain::repo::{Repo, Visibility};
use secrecy::SecretString;
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{Config, GitHubClient};

const BASE: &str = "/repos/example-org/example.project";

fn token() -> SecretString {
    SecretString::from("fake-token-SENTINEL")
}

fn client(server: &MockServer) -> GitHubClient {
    let base: &'static str = Box::leak(server.uri().into_boxed_str());
    GitHubClient::with(Config {
        base,
        web: base,
        insecure: true,
        ..Config::default()
    })
    .unwrap()
}

fn repo() -> Repo {
    Repo {
        id: RepoId(7),
        account_id: AccountId(1),
        owner: "example-org".to_owned(),
        name: "example.project".to_owned(),
        visibility: Visibility::Private,
        default_branch: "main".to_owned(),
        archived: false,
        fork: false,
        last_activity: None,
    }
}

async fn serve(server: &MockServer, route: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(format!("{BASE}{route}")))
        .respond_with(response)
        .mount(server)
        .await;
}

fn ok(body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn sha(digit: char) -> String {
    digit.to_string().repeat(40)
}

/// Se construye: el repositorio no lleva cadenas con forma de credencial.
fn fake() -> String {
    format!("ghp_{}", "a1B2".repeat(8))
}

fn run_json(id: u64, updated_at: &str) -> Value {
    json!({
        "id": id, "display_title": "Example change", "run_number": 8, "run_attempt": 2,
        "path": ".github/workflows/ci.yml@refs/heads/main", "workflow_id": 55, "head_branch": "fix/a b",
        "head_sha": sha('a'), "status": "completed", "conclusion": "failure",
        "head_commit": { "message": format!("use {}\n\nbody", fake()),
                         "author": { "name": "someone", "email": "someone@example.test" } },
        "pull_requests": [], "run_started_at": "2026-01-01T10:00:00Z", "updated_at": updated_at
    })
}

#[tokio::test]
async fn reads_a_run_and_its_history_without_leaking_or_inventing_durations() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/actions/runs/3",
        ok(&run_json(3, "2026-01-01T10:02:00Z")),
    )
    .await;
    Mock::given(path(format!("{BASE}/actions/workflows/55/runs")))
        .and(query_param("branch", "fix/a b"))
        .and(query_param("per_page", "20"))
        .respond_with(ok(&json!({ "workflow_runs": [
            run_json(3, "2026-01-01T10:02:00Z"),
            // Registros caducados a los 90 días.
            run_json(2, "2026-04-01T10:01:00Z"),
            run_json(1, "2026-01-01T10:00:00Z"),
        ] })))
        .mount(&server)
        .await;
    let github = client(&server);

    let info = github.run_info(&repo(), RunId(3), &token()).await.unwrap();
    let history = github
        .flow_runs(&repo(), info.workflow_id, &info.branch, &token())
        .await
        .unwrap();

    assert_eq!(
        info.workflow_path.as_deref(),
        Some(".github/workflows/ci.yml")
    );
    assert_eq!((info.number, info.attempt, info.pull_request), (8, 2, None));
    assert_eq!(info.commit_message, Some(format!("use {MASK}")));
    assert_eq!(info.author.as_deref(), Some("someone"));
    let durations: Vec<_> = history.iter().map(|run| run.duration).collect();
    assert_eq!(durations, [Some(Duration::from_secs(120)), None, None]);
}

#[tokio::test]
async fn annotations_come_masked_and_a_refusal_is_told() {
    let server = MockServer::start().await;
    let long = format!("token {} {}", fake(), "x ".repeat(400));
    serve(
        &server,
        "/check-runs/9/annotations",
        ok(&json!([
            { "path": "src/lib.rs", "start_line": 4, "annotation_level": "warning", "message": long },
            { "path": ".github", "start_line": 0, "annotation_level": "failure", "message": null },
        ])),
    )
    .await;
    serve(
        &server,
        "/check-runs/10/annotations",
        ResponseTemplate::new(403),
    )
    .await;
    let github = client(&server);

    let found = github
        .annotations(&repo(), JobId(9), &token())
        .await
        .unwrap();

    assert!(found[0].message.contains(MASK) && !found[0].message.contains(&fake()));
    assert_eq!(found[0].message.chars().count(), 500);
    assert_eq!((found[0].line, found[1].line), (Some(4), None));
    assert_eq!(
        github.annotations(&repo(), JobId(10), &token()).await,
        Err(FetchError::NoPermission)
    );
}

async fn flow(server: &MockServer, name: &str, body: &[u8]) {
    Mock::given(path(format!("{BASE}/contents/.github/workflows/{name}")))
        .and(query_param("ref", sha('a')))
        .and(header("accept", "application/vnd.github.raw+json"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body.to_vec()))
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_workflow_file_is_analysed_and_shown_masked() {
    let server = MockServer::start().await;
    let good = format!(
        "on: push\njobs:\n  a:\n    env:\n      API_TOKEN: {}\n  b:\n    needs: a\n    uses: ./.github/workflows/x.yml\n",
        fake()
    );
    flow(&server, "good.yml", good.as_bytes()).await;
    flow(&server, "bad.yml", b"jobs:\n  a:\n   - x\n  b: [\n").await;
    flow(&server, "alias.yml", b"jobs:\n  a: &a {}\n  b: *a\n").await;
    flow(&server, "binary.yml", b"a\0b").await;
    flow(&server, "large.yml", &vec![b'a'; 300 * 1024]).await;
    let github = client(&server);
    let read = |name: &'static str| {
        let (github, path, commit) = (&github, format!(".github/workflows/{name}"), sha('a'));
        async move {
            github
                .workflow(&repo(), &path, &commit, &token())
                .await
                .unwrap()
        }
    };

    let good = read("good.yml").await;
    let WorkflowRead::Understood(jobs) = good.read else {
        panic!("{:?}", good.read);
    };
    assert_eq!(jobs[1].needs, ["a"]);
    assert_eq!(jobs[1].uses.as_deref(), Some("./.github/workflows/x.yml"));
    let lines = good.content.unwrap();
    assert_eq!(lines.len(), 8);
    assert!(lines[4].text.contains(MASK) && !lines[4].text.contains(&fake()));

    let bad = read("bad.yml").await.read;
    assert!(
        matches!(bad, WorkflowRead::Invalid { line: Some(_), .. }),
        "{bad:?}"
    );
    assert_eq!(read("alias.yml").await.read, WorkflowRead::Unsupported);
    assert_eq!(read("binary.yml").await.content, Err(NoCode::Binary));
    assert_eq!(read("large.yml").await.content, Err(NoCode::TooLarge));
    assert_eq!(read("gone.yml").await.content, Err(NoCode::Gone));
    // Otra ruta ni se pide.
    let before = server.received_requests().await.unwrap().len();
    let other = github
        .workflow(&repo(), "README.md", &sha('a'), &token())
        .await;
    assert_eq!(other, Err(FetchError::Unavailable));
    assert_eq!(server.received_requests().await.unwrap().len(), before);
}

#[tokio::test]
async fn branches_and_commits_keep_every_parent_and_survive_a_deleted_author() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/branches",
        ok(&json!([
            { "name": "feature/a/b", "protected": true, "commit": { "sha": sha('a') } },
            { "name": "odd", "commit": { "sha": "not-a-sha" } },
        ]))
        .insert_header("etag", "\"branches\""),
    )
    .await;
    Mock::given(path(format!("{BASE}/commits")))
        .and(query_param("sha", sha('a')))
        .and(query_param("per_page", "60"))
        .respond_with(ok(&json!([{
            "sha": sha('a'),
            "parents": [{ "sha": sha('b') }, { "sha": sha('c') }, { "sha": sha('d') }],
            "author": null,
            "commit": { "message": "Merge\n\nbody", "author": { "name": "gone" },
                        "committer": { "date": "2026-01-01T10:00:00Z" } }
        }])))
        .mount(&server)
        .await;
    Mock::given(path(format!("{BASE}/commits")))
        .and(query_param("sha", "main"))
        .respond_with(
            ResponseTemplate::new(409)
                .set_body_json(json!({ "message": "Git Repository is empty." })),
        )
        .mount(&server)
        .await;
    let github = client(&server);

    let list = github.branches(&repo(), &token()).await.unwrap();
    let commits = github.commits(&repo(), &sha('a'), &token()).await.unwrap();

    assert_eq!(list.branches.len(), 1);
    assert_eq!(list.branches[0].protected, Some(true));
    assert_eq!(commits[0].parents.len(), 3);
    assert_eq!(commits[0].author.as_deref(), Some("gone"));
    assert_eq!(commits[0].message, "Merge");
    assert_eq!(
        github.commits(&repo(), "main", &token()).await,
        Err(FetchError::Unavailable)
    );
    // Recién pedido no vuelve a salir a la red.
    let before = server.received_requests().await.unwrap().len();
    github.branches(&repo(), &token()).await.unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), before);
    for request in server.received_requests().await.unwrap() {
        assert_eq!(request.method.as_str(), "GET");
    }
}

#[tokio::test]
async fn a_commit_comes_with_its_text_masked_and_its_secret_files_closed() {
    let server = MockServer::start().await;
    let token_like = format!("ghp_{}", "a1B2".repeat(8));
    let commit = sha('c');
    let body = json!({
        "sha": commit,
        "parents": [{ "sha": sha('b') }, { "sha": "not-a-sha" }],
        "author": null,
        "commit": {
            "message": format!("Change {token_like}\n\nWrite to person@example.test\n{token_like}"),
            "author": { "name": "Example Person", "email": "person@example.test" },
            "committer": { "name": "x", "date": "2026-01-02T03:04:05Z" },
            "verification": { "verified": true }
        },
        "stats": { "additions": 2, "deletions": 1 },
        "files": [
            { "filename": "src/a.rs", "status": "modified", "additions": 1, "deletions": 1,
              "patch": format!("@@ -1 +1 @@\n-old\n+let t = \"{token_like}\";") },
            { "filename": ".env", "status": "added", "additions": 1, "deletions": 0,
              "patch": "@@ -0,0 +1 @@\n+A=visiblevalue" }
        ]
    });
    serve(&server, &format!("/commits/{commit}"), ok(&body)).await;
    let github = client(&server);

    let found = github
        .commit_detail(&repo(), &commit, &token())
        .await
        .unwrap();

    assert_eq!(found.parents, [sha('b')]);
    assert_eq!(found.author.as_deref(), Some("Example Person"));
    assert_eq!((found.additions, found.verified), (2, Some(true)));
    assert_eq!(found.files[1].diff, Diff::Withheld(NoDiff::SecretsFile));
    let Diff::Lines { hunks, .. } = &found.files[0].diff else {
        panic!("no lines");
    };
    let shown = format!(
        "{} {} {}",
        found.title,
        found.body,
        hunks[0]
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<String>()
    );
    for hidden in [token_like.as_str(), "person@example", "visiblevalue"] {
        assert!(!shown.contains(hidden), "{hidden}: {shown}");
    }
    assert!(shown.contains(MASK));

    // Lo que no es un identificador no llega a pedirse.
    for bad in ["main", "../../user", "abc"] {
        let refused = github.commit_detail(&repo(), bad, &token()).await;
        assert_eq!(refused.unwrap_err(), FetchError::Unavailable);
    }
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method.as_str(), "GET");
}

#[tokio::test]
async fn tags_point_at_their_commits() {
    let server = MockServer::start().await;
    let body = json!([{ "name": "v1.0.0", "commit": { "sha": sha('a') } }]);
    serve(&server, "/tags", ok(&body)).await;

    let found = client(&server).tags(&repo(), &token()).await.unwrap();

    assert_eq!(found, [("v1.0.0".to_owned(), sha('a'))]);
}

#[tokio::test]
async fn the_overview_keeps_what_it_could_read_and_says_when_something_failed() {
    let server = MockServer::start().await;
    let summary = json!({
        "description": "Write to person@example.test",
        "topics": ["example"],
        "license": { "spdx_id": "NOASSERTION", "name": "Other" },
        "stargazers_count": 4, "watchers_count": 4, "subscribers_count": 2, "forks_count": 1,
        "size": 12, "created_at": "2026-01-02T03:04:05Z"
    });
    serve(&server, "", ok(&summary)).await;
    serve(&server, "/languages", ok(&json!({ "Rust": 75, "CSS": 25 }))).await;
    serve(&server, "/releases/latest", ResponseTemplate::new(404)).await;
    serve(&server, "/contributors", ResponseTemplate::new(202)).await;
    serve(&server, "/commits", ok(&json!([]))).await;
    let github = client(&server);

    let found = github.repo_profile(&repo(), &token()).await.unwrap();

    assert!(!found.partial);
    assert_eq!((found.stars, found.watchers, found.forks), (4, 2, 1));
    assert_eq!(found.license.as_deref(), Some("Other"));
    assert!(!found.description.unwrap().contains("person@"));
    assert_eq!(found.languages[0].tenths, 750);
    assert_eq!(found.latest_release, None);
    assert_eq!(found.contributors, []);

    server.reset().await;
    serve(&server, "", ok(&summary)).await;
    let github = client(&server);

    let found = github.repo_profile(&repo(), &token()).await.unwrap();

    assert!(found.partial && found.languages.is_empty());

    server.reset().await;
    let gone = client(&server).repo_profile(&repo(), &token()).await;
    assert_eq!(gone.unwrap_err(), FetchError::Unavailable);
}
