//! Contra un servidor local con datos ficticios: lo que se pide al mirar una ejecución y el grafo de ramas.

use std::time::Duration;

use pluton_application::ports::{FetchError, InsightSource};
use pluton_domain::detail::NoCode;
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
