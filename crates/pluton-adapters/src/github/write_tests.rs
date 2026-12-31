//! Lo que se escribe, contra un servidor local: la petición exacta de cada acción y qué significa cada respuesta.

use std::time::Duration;

use pluton_application::ports::{
    DetailSource, FetchError, IdentityProvider, RemoteWriter, WriteError,
};
use pluton_domain::id::RunId;
use pluton_domain::remote::{MergeMethod, RemoteAction, TokenWrites, Verdict};
use pluton_domain::sync::SyncError;
use secrecy::SecretString;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::tests::{client, config, repo, token};
use super::{Config, GitHubClient};

const BASE: &str = "/repos/example-org/example.project";
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn comment() -> RemoteAction {
    RemoteAction::Comment {
        number: 7,
        body: "Hola".to_owned(),
    }
}

fn merge() -> RemoteAction {
    RemoteAction::Merge {
        number: 7,
        method: MergeMethod::Squash,
        head: HEAD.to_owned(),
        base: "main".to_owned(),
    }
}

async fn answering(status: u16, body: Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn each_action_sends_exactly_one_known_request() {
    let review = |verdict| RemoteAction::Review {
        number: 7,
        verdict,
        body: "x".to_owned(),
        head: HEAD.to_owned(),
    };
    let rerun = |only_failed| RemoteAction::Rerun {
        run: RunId(5),
        only_failed,
    };
    let create = RemoteAction::Create {
        title: "Uno".to_owned(),
        body: String::new(),
        head: "feature/x".to_owned(),
        base: "main".to_owned(),
        commit: HEAD.to_owned(),
        draft: true,
    };
    for (action, verb, route, body) in [
        (
            merge(),
            "PUT",
            "/pulls/7/merge",
            json!({ "sha": HEAD, "merge_method": "squash" }),
        ),
        (
            review(Verdict::Approve),
            "POST",
            "/pulls/7/reviews",
            json!({ "event": "APPROVE", "body": "x", "commit_id": HEAD }),
        ),
        (
            review(Verdict::RequestChanges),
            "POST",
            "/pulls/7/reviews",
            json!({ "event": "REQUEST_CHANGES", "body": "x", "commit_id": HEAD }),
        ),
        (
            comment(),
            "POST",
            "/issues/7/comments",
            json!({ "body": "Hola" }),
        ),
        (
            RemoteAction::Close { number: 7 },
            "PATCH",
            "/pulls/7",
            json!({ "state": "closed" }),
        ),
        (
            RemoteAction::Reopen { number: 7 },
            "PATCH",
            "/pulls/7",
            json!({ "state": "open" }),
        ),
        (
            create,
            "POST",
            "/pulls",
            json!({ "title": "Uno", "body": "", "head": "feature/x", "base": "main", "draft": true }),
        ),
        (rerun(false), "POST", "/actions/runs/5/rerun", json!({})),
        (
            rerun(true),
            "POST",
            "/actions/runs/5/rerun-failed-jobs",
            json!({}),
        ),
        (
            RemoteAction::Cancel { run: RunId(5) },
            "POST",
            "/actions/runs/5/cancel",
            json!({}),
        ),
    ] {
        let server = answering(201, json!({ "number": 12 })).await;
        let done = client(&server).act(&repo(), &action, &token()).await;

        let created = matches!(action, RemoteAction::Create { .. }).then_some(12);
        assert_eq!(done, Ok(created));
        let sent = server.received_requests().await.unwrap();
        assert_eq!(sent.len(), 1, "{action:?}");
        assert_eq!(sent[0].method.as_str(), verb);
        assert_eq!(sent[0].url.path(), format!("{BASE}{route}"));
        assert_eq!(sent[0].url.query(), None);
        assert_eq!(sent[0].body_json::<Value>().unwrap(), body);
    }
}

#[tokio::test]
async fn a_refusal_says_why_without_its_text() {
    let cancel = RemoteAction::Cancel { run: RunId(5) };
    let forbidden = WriteError::Fetch(FetchError::NoPermission);
    for (action, status, message, expected) in [
        (
            merge(),
            405,
            "Pull Request is not mergeable",
            WriteError::NotMergeable,
        ),
        (
            merge(),
            409,
            "Head branch was modified",
            WriteError::HeadMoved,
        ),
        (
            merge(),
            403,
            "Resource not accessible by personal access token",
            forbidden,
        ),
        (merge(), 404, "Not Found", forbidden),
        (merge(), 422, "Validation Failed", WriteError::Rejected),
        (merge(), 307, "Moved", WriteError::Rejected),
        (
            comment(),
            401,
            "Bad credentials",
            WriteError::Fetch(FetchError::Failed(SyncError::Unauthorized)),
        ),
        (
            comment(),
            403,
            "You have exceeded a secondary rate limit",
            WriteError::Fetch(FetchError::Failed(SyncError::RateLimited)),
        ),
        (
            comment(),
            422,
            "Review Can not approve your own pull request",
            WriteError::OwnPull,
        ),
        (
            comment(),
            422,
            "A pull request already exists for example-org:x.",
            WriteError::AlreadyExists,
        ),
        (
            comment(),
            422,
            "No commits between main and x",
            WriteError::NothingToMerge,
        ),
        (
            cancel.clone(),
            409,
            "Cannot cancel a workflow run that is completed.",
            WriteError::RunState,
        ),
        (
            cancel.clone(),
            403,
            "This workflow run cannot be retried",
            WriteError::RunState,
        ),
        (
            cancel.clone(),
            403,
            "Resource not accessible by personal access token",
            forbidden,
        ),
        (
            cancel,
            403,
            "Must have admin rights to Repository.",
            forbidden,
        ),
    ] {
        // La dirección de la documentación nombra la operación: no debe contar como motivo.
        let body = json!({
            "message": message,
            "documentation_url": "https://docs.example.test/rest/actions/workflow-runs#re-run-a-workflow"
        });
        let server = answering(status, body).await;
        let answer = client(&server).act(&repo(), &action, &token()).await;
        assert_eq!(answer, Err(expected), "{status} {message}");
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn what_may_have_been_done_is_uncertain_and_never_sent_twice() {
    let server = answering(502, json!({})).await;
    let answer = client(&server).act(&repo(), &merge(), &token()).await;
    assert_eq!(answer, Err(WriteError::Uncertain));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);

    let slow = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
        .mount(&slow)
        .await;
    let impatient = GitHubClient::with(Config {
        timeout: Duration::from_millis(200),
        ..config(&slow)
    })
    .unwrap();
    let answer = impatient.act(&repo(), &merge(), &token()).await;
    assert_eq!(answer, Err(WriteError::Uncertain));
    assert_eq!(slow.received_requests().await.unwrap().len(), 1);

    // Sin nadie escuchando no llegó a salir.
    let nobody = client(&server);
    drop(server);
    let gone = GitHubClient::with(Config {
        base: "http://127.0.0.1:1",
        ..config(&slow)
    })
    .unwrap();
    drop(nobody);
    let answer = gone.act(&repo(), &merge(), &token()).await;
    assert_eq!(
        answer,
        Err(WriteError::Fetch(FetchError::Failed(SyncError::Network)))
    );
}

#[tokio::test]
async fn a_classic_token_says_what_it_can_do_and_others_do_not() {
    let body = json!({
        "permissions": { "push": true }, "allow_squash_merge": true, "allow_merge_commit": false,
        "allow_rebase_merge": true
    });
    for (secret, scopes, expected) in [
        (
            "ghp_example",
            Some("read:org, repo, workflow"),
            TokenWrites::Yes,
        ),
        ("ghp_example", Some("public_repo"), TokenWrites::No),
        ("ghp_example", None, TokenWrites::No),
        ("github_pat_example", None, TokenWrites::Unknown),
        ("github_pat_example", Some(""), TokenWrites::Unknown),
    ] {
        let server = MockServer::start().await;
        let mut answer = ResponseTemplate::new(200).set_body_json(&body);
        if let Some(scopes) = scopes {
            answer = answer.insert_header("x-oauth-scopes", scopes);
        }
        Mock::given(method("GET"))
            .and(path(BASE))
            .respond_with(answer)
            .mount(&server)
            .await;
        let powers = client(&server)
            .powers(&repo(), &SecretString::from(secret))
            .await
            .unwrap();
        assert_eq!(powers.token, expected, "{secret} {scopes:?}");
        assert!(powers.push);
        assert_eq!(powers.methods, [MergeMethod::Squash, MergeMethod::Rebase]);
    }
}

#[tokio::test]
async fn a_classic_token_lists_its_owners_even_without_reading_organizations() {
    let server = MockServer::start().await;
    Mock::given(path("/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "login": "example-user" })))
        .mount(&server)
        .await;
    Mock::given(path("/user/orgs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{ "login": "example-org" }])))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/user/orgs"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "message": "no" })))
        .mount(&server)
        .await;
    let github = client(&server);
    let classic = SecretString::from("ghp_example");

    assert_eq!(
        github.owners(&classic).await.unwrap(),
        ["example-user", "example-org"]
    );
    assert_eq!(github.owners(&classic).await.unwrap(), ["example-user"]);
    assert_eq!(github.owners(&token()).await.unwrap(), [] as [String; 0]);
}

/// Lo que se enseña después de actuar es lo de ahora, con sus archivos, también si no se sabe qué ha pasado.
#[tokio::test]
async fn after_acting_the_pull_and_its_files_are_read_again_together() {
    for status in [200, 405, 502] {
        let server = MockServer::start().await;
        let pull = |sha: &str| {
            json!({
                "number": 7, "title": "x", "state": "open", "html_url": "https://github.com/e/p/pull/7",
                "head": { "sha": sha, "ref": "x" }, "base": { "ref": "main" }, "mergeable": true,
                "mergeable_state": "clean", "changed_files": 1
            })
        };
        let file = |name: &str| json!([{ "filename": name, "status": "added" }]);
        for (route, first, second) in [
            ("/pulls/7", pull(HEAD), pull(&"b".repeat(40))),
            ("/pulls/7/files", file("a.rs"), file("b.rs")),
        ] {
            // El PR se lee antes y después de sus archivos.
            let before = if route.ends_with("files") { 1 } else { 2 };
            for (body, times) in [(first, before), (second, 9)] {
                Mock::given(method("GET"))
                    .and(path(format!("{BASE}{route}")))
                    .respond_with(ResponseTemplate::new(200).set_body_json(body))
                    .up_to_n_times(times)
                    .mount(&server)
                    .await;
            }
        }
        Mock::given(method("PUT"))
            .respond_with(ResponseTemplate::new(status).set_body_json(json!({ "message": "x" })))
            .mount(&server)
            .await;
        let github = client(&server);
        let seen = github.pull_request(&repo(), 7, &token()).await.unwrap();
        assert_eq!(
            (seen.head_sha.as_str(), seen.files[0].path.as_str()),
            (HEAD, "a.rs")
        );

        let _answer = github.act(&repo(), &merge(), &token()).await;

        let now = github.pull_request(&repo(), 7, &token()).await.unwrap();
        assert_eq!(now.head_sha, "b".repeat(40), "{status}");
        assert_eq!(now.files[0].path, "b.rs", "{status}");
    }
}

#[tokio::test]
async fn the_head_of_a_branch_is_read_by_its_whole_name() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{BASE}/git/ref/heads/feature/x")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "object": { "sha": HEAD } })),
        )
        .mount(&server)
        .await;
    let github = client(&server);
    let now = github.branch_now(&repo(), "feature/x", &token()).await;
    assert_eq!(now.as_deref(), Ok(HEAD));
}

/// Si suben algo entre leer el PR y leer sus archivos, no se enseñan mezclados.
#[tokio::test]
async fn a_push_between_the_pull_and_its_files_is_noticed() {
    let server = MockServer::start().await;
    let pull = |sha: &str| {
        json!({
            "number": 7, "title": "x", "state": "open", "html_url": "https://github.com/e/p/pull/7",
            "head": { "sha": sha, "ref": "x" }, "base": { "ref": "main" }, "mergeable": true,
            "mergeable_state": "clean", "changed_files": 1
        })
    };
    let new = "b".repeat(40);
    for (route, body, times) in [
        ("/pulls/7", pull(HEAD), 1),
        ("/pulls/7", pull(&new), 9),
        (
            "/pulls/7/files",
            json!([{ "filename": "b.rs", "status": "added" }]),
            9,
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("{BASE}{route}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .up_to_n_times(times)
            .mount(&server)
            .await;
    }
    let seen = client(&server)
        .pull_request(&repo(), 7, &token())
        .await
        .unwrap();
    assert_eq!((seen.head_sha, seen.files[0].path.as_str()), (new, "b.rs"));
}
