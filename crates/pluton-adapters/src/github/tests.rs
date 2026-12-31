//! Contra un servidor local (`wiremock`) con datos ficticios: nada sale a la red.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pluton_application::ports::{
    AlertSource, CiSource, DeploymentSource, DetailSource, FetchError, IdentityProvider,
    PackageSource, PullRequestSource, ReleaseSource, RepoSource,
};
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::alert::{AlertKind, AlertState, Severity};
use pluton_domain::ci::{Conclusion, RunStatus, RunnerOrigin};
use pluton_domain::deployment::DeploymentState;
use pluton_domain::detail::{
    DependencyScope, FileStatus, LocationKind, MAX_DESCRIPTION, NoCode, Relationship, SecretCode,
    Validity,
};
use pluton_domain::id::{AccountId, JobId, RepoId, RunId};
use pluton_domain::labels::LabelRules;
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::{Resource, SyncError};
use pluton_domain::text::MAX_PATH;
use pluton_domain::time::Timestamp;
use secrecy::SecretString;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::{Config, GitHubClient};

/// Valor centinela: solo puede viajar en la cabecera `Authorization` de la API.
const SENTINEL: &str = "fake-token-SENTINEL";
const NOW: &str = "2026-12-27T10:00:00Z";

pub(super) fn token() -> SecretString {
    SecretString::from(SENTINEL)
}

pub(super) fn config(server: &MockServer) -> Config {
    let base: &'static str = Box::leak(server.uri().into_boxed_str());
    Config {
        base,
        web: base,
        download_hosts: &["127.0.0.1"],
        insecure: true,
        ..Config::default()
    }
}

pub(super) fn client(server: &MockServer) -> GitHubClient {
    GitHubClient::with(config(server)).unwrap()
}

pub(super) fn repo() -> Repo {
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

fn account(owner_type: OwnerType, owner: &str) -> Account {
    Account {
        id: AccountId(1),
        owner: owner.to_owned(),
        owner_type,
        expires_at: None,
        access: AccessState::Granted,
    }
}

const BASE: &str = "/repos/example-org/example.project";

fn ok(body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn refused(status: u16, message: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "message": message }))
}

async fn serve(server: &MockServer, route: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(response)
        .mount(server)
        .await;
}

async fn requests(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap()
}

fn repo_json(id: u64, owner: &str, name: &str, visibility: &str) -> Value {
    json!({
        "id": id, "name": name, "owner": { "login": owner }, "private": visibility != "public",
        "visibility": visibility, "default_branch": "main", "archived": false, "pushed_at": NOW,
        "a_new_field": { "nested": true }
    })
}

fn link(server: &MockServer, target: &str) -> String {
    format!(
        "<{}{target}>; rel=\"next\", <{}/x>; rel=\"last\"",
        server.uri(),
        server.uri()
    )
}

fn pull_json(number: u32) -> Value {
    json!({
        "id": 100 + number, "number": number, "title": "Example change", "user": { "login": "someone" },
        "draft": false, "head": { "ref": "feature/x", "sha": "abc123" },
        "html_url": format!("https://github.com/example-org/example.project/pull/{number}")
    })
}

const UNAUTHORIZED: FetchError = FetchError::Failed(SyncError::Unauthorized);
const LIMITED: FetchError = FetchError::Failed(SyncError::RateLimited);
const INVALID: FetchError = FetchError::Failed(SyncError::InvalidResponse);
const NETWORK: FetchError = FetchError::Failed(SyncError::Network);
const SLOW: FetchError = FetchError::Failed(SyncError::Slow);
const SERVER: FetchError = FetchError::Failed(SyncError::Server);

// --- Repositorios, paginación y ETag ---

#[tokio::test]
async fn lists_every_page_of_the_users_own_repositories() {
    let server = MockServer::start().await;
    Mock::given(path("/user/repos"))
        .and(query_param_is_missing("page"))
        .and(query_param("affiliation", "owner"))
        .and(query_param("per_page", "100"))
        .respond_with(
            ok(&json!([repo_json(1, "example-user", "one", "private")]))
                .insert_header("link", link(&server, "/user/repos?page=2").as_str()),
        )
        .mount(&server)
        .await;
    Mock::given(path("/user/repos"))
        .and(query_param("page", "2"))
        .respond_with(ok(&json!([
            repo_json(2, "Example-User", "two", "public"),
            repo_json(3, "someone-else", "three", "public"),
            repo_json(4, "example-user", "..", "public"),
            { "id": 5, "name": "five", "owner": { "login": "example-user" }, "private": true,
              "visibility": "something-new", "default_branch": null, "pushed_at": null }
        ])))
        .mount(&server)
        .await;

    let repos = client(&server)
        .repos(&account(OwnerType::User, "example-user"), &token())
        .await
        .unwrap();

    let names: Vec<_> = repos
        .iter()
        .map(|r| (r.name.as_str(), r.visibility))
        .collect();
    assert_eq!(
        names,
        [
            ("one", Visibility::Private),
            ("two", Visibility::Public),
            ("five", Visibility::Private)
        ]
    );
    assert_eq!(repos[0].last_activity, Some(Timestamp(1_798_365_600)));
    for request in requests(&server).await {
        assert_eq!(request.method.as_str(), "GET");
        assert_eq!(
            request.headers["authorization"],
            format!("Bearer {SENTINEL}")
        );
        assert_eq!(request.headers["x-github-api-version"], "2022-11-28");
        assert!(
            request.headers["user-agent"]
                .to_str()
                .unwrap()
                .starts_with("pluton-control/")
        );
        assert!(!request.url.as_str().contains(SENTINEL));
    }
}

#[tokio::test]
async fn organizations_use_their_own_route() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/orgs/example-org/repos",
        ok(&json!([repo_json(1, "example-org", "one", "internal")])),
    )
    .await;

    let repos = client(&server)
        .repos(&account(OwnerType::Organization, "example-org"), &token())
        .await
        .unwrap();

    assert_eq!(repos[0].visibility, Visibility::Internal);
}

#[tokio::test]
async fn never_follows_a_next_page_to_another_server() {
    let server = MockServer::start().await;
    let other = MockServer::start().await;
    for target in [
        format!("<{}/steal>; rel=\"next\"", other.uri()),
        format!("<{}>; rel=\"next\"", server.uri().replace("//", "//user@")),
        "<not a url>; rel=\"next\"".to_owned(),
    ] {
        server.reset().await;
        serve(
            &server,
            &format!("{BASE}/pulls"),
            ok(&json!([])).insert_header("link", target.as_str()),
        )
        .await;

        let result = client(&server).open_pull_requests(&repo(), &token()).await;

        assert_eq!(result.unwrap_err(), INVALID, "{target}");
    }
    assert!(requests(&other).await.is_empty());
}

#[tokio::test]
async fn too_many_pages_are_an_error_not_a_partial_list() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!([pull_json(1)])).insert_header(
            "link",
            link(&server, &format!("{BASE}/pulls?page=2")).as_str(),
        ),
    )
    .await;
    let client = GitHubClient::with(Config {
        max_pages: 3,
        ..config(&server)
    })
    .unwrap();

    let result = client.open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), INVALID);
    assert_eq!(requests(&server).await.len(), 3);
}

#[tokio::test]
async fn an_unchanged_answer_is_revalidated_and_reused() {
    let server = MockServer::start().await;
    let route = format!("{BASE}/pulls");
    Mock::given(path(route.as_str()))
        .and(header("if-none-match", "\"v1\""))
        .respond_with(ResponseTemplate::new(304))
        .mount(&server)
        .await;
    serve(
        &server,
        &route,
        ok(&json!([pull_json(1)])).insert_header("etag", "\"v1\""),
    )
    .await;
    let client = client(&server);

    let first = client.open_pull_requests(&repo(), &token()).await.unwrap();
    let second = client.open_pull_requests(&repo(), &token()).await.unwrap();

    assert_eq!(first, second);
    assert_eq!(first[0].author, "someone");
    let sent = requests(&server).await;
    assert!(!sent[0].headers.contains_key("if-none-match"));
    assert_eq!(sent[1].headers["if-none-match"], "\"v1\"");

    // Otro token no reutiliza nada del primero.
    let other = SecretString::from("another-token");
    client.open_pull_requests(&repo(), &other).await.unwrap();
    assert!(
        !requests(&server).await[2]
            .headers
            .contains_key("if-none-match")
    );
}

#[tokio::test]
async fn a_full_last_page_is_not_revalidated_so_a_new_page_is_seen() {
    let server = MockServer::start().await;
    let full: Vec<Value> = (1..=100).map(pull_json).collect();
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!(full)).insert_header("etag", "\"v1\""),
    )
    .await;
    let client = client(&server);

    client.open_pull_requests(&repo(), &token()).await.unwrap();
    client.open_pull_requests(&repo(), &token()).await.unwrap();

    assert!(
        !requests(&server).await[1]
            .headers
            .contains_key("if-none-match")
    );
}

#[tokio::test]
async fn an_unexpected_304_is_an_error() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ResponseTemplate::new(304),
    )
    .await;

    let result = client(&server).open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), INVALID);
}

// --- Alertas ---

#[tokio::test]
async fn reads_dependency_alerts_tolerating_unknown_values() {
    let server = MockServer::start().await;
    let alert = |number: u32, state: &str, severity: &str| {
        json!({
            "number": number, "state": state,
            "security_advisory": { "summary": "Example advisory", "severity": "low" },
            "security_vulnerability": { "severity": severity },
            "html_url": "https://github.com/example-org/example.project/security/dependabot/1",
            "created_at": NOW
        })
    };
    serve(
        &server,
        &format!("{BASE}/dependabot/alerts"),
        ok(&json!([
            alert(1, "open", "critical"),
            alert(2, "auto_dismissed", "medium"),
            alert(3, "fixed", "low"),
            alert(4, "something-new", "apocalyptic"),
            { "number": 5, "state": "dismissed",
              "security_advisory": { "summary": null, "severity": "moderate" },
              "html_url": "https://github.com/x", "created_at": NOW }
        ])),
    )
    .await;

    let alerts = client(&server)
        .dependabot_alerts(&repo(), &token())
        .await
        .unwrap();

    let read: Vec<_> = alerts
        .iter()
        .map(|a| match &a.kind {
            AlertKind::Dependabot { severity, .. } => (a.state, *severity),
            AlertKind::SecretScanning { .. } => panic!("unexpected kind"),
        })
        .collect();
    assert_eq!(
        read,
        [
            (AlertState::Open, Severity::Critical),
            (AlertState::Dismissed, Severity::Medium),
            (AlertState::Fixed, Severity::Low),
            (AlertState::Open, Severity::High),
            (AlertState::Dismissed, Severity::Medium),
        ]
    );
    assert_eq!(
        requests(&server).await[0].url.query(),
        Some("state=open&per_page=100")
    );
}

#[tokio::test]
async fn secret_alerts_always_hide_the_secret_and_never_keep_it() {
    let server = MockServer::start().await;
    let route = format!("{BASE}/secret-scanning/alerts");
    let alert = |number: u32| {
        json!({
            "number": number, "state": "open", "secret": "LEAKED-VALUE",
            "secret_type": "example_key", "secret_type_display_name": "Example key",
            "html_url": "https://github.com/example-org/example.project/security/secret-scanning/1",
            "created_at": NOW
        })
    };
    Mock::given(path(route.as_str()))
        .and(query_param_is_missing("page"))
        .respond_with(ok(&json!([alert(1)])).insert_header(
            "link",
            // Una siguiente página que «olvida» ocultar el secreto.
            link(&server, &format!("{route}?page=2&hide_secret=false")).as_str(),
        ))
        .mount(&server)
        .await;
    Mock::given(path(route.as_str()))
        .and(query_param("page", "2"))
        .respond_with(ok(&json!([alert(2)])))
        .mount(&server)
        .await;

    let alerts = client(&server)
        .secret_alerts(&repo(), &token())
        .await
        .unwrap();

    assert_eq!(alerts.len(), 2);
    assert!(!format!("{alerts:?}").contains("LEAKED-VALUE"));
    for request in requests(&server).await {
        let hide: Vec<_> = request
            .url
            .query_pairs()
            .filter(|(name, _)| name == "hide_secret")
            .map(|(_, value)| value.into_owned())
            .collect();
        assert_eq!(hide, ["true"]);
    }
}

fn secret_json(number: u32) -> Value {
    json!({
        "number": number, "state": "open", "secret_type": "example_key", "created_at": NOW,
        "html_url": "https://github.com/example-org/example.project/security/secret-scanning/1"
    })
}

#[tokio::test]
async fn the_first_location_of_a_secret_is_read_leniently() {
    let cases = [
        (
            json!({ "path": "src/app.env", "start_line": 4, "commit_sha": "abc", "extra": [1] }),
            Some("src/app.env"),
            Some(4),
        ),
        (json!(null), None, None),
        (json!("src/app.env"), None, None),
        (json!([{ "path": "src/app.env" }]), None, None),
        (
            json!({ "issue_body_url": "https://example.test/1" }),
            None,
            None,
        ),
        (json!({ "path": 7, "start_line": 4 }), None, None),
        (
            json!({ "path": "a.env", "start_line": "4" }),
            Some("a.env"),
            None,
        ),
        (
            json!({ "path": "a.env", "start_line": -1 }),
            Some("a.env"),
            None,
        ),
        (
            json!({ "path": "a.env", "start_line": 0 }),
            Some("a.env"),
            None,
        ),
        (
            json!({ "path": "a.env", "start_line": 5_000_000_000_u64 }),
            Some("a.env"),
            None,
        ),
        (
            json!({ "path": "a\u{1b}[31m.env", "start_line": 4 }),
            None,
            None,
        ),
        (
            json!({ "path": "a".repeat(MAX_PATH + 1), "start_line": 4 }),
            None,
            None,
        ),
    ];
    let mut listed: Vec<Value> = (1..)
        .zip(&cases)
        .map(|(number, (location, ..))| {
            let mut alert = secret_json(number);
            alert["first_location_detected"] = location.clone();
            alert
        })
        .collect();
    // Sin el campo.
    listed.push(secret_json(99));
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/secret-scanning/alerts"),
        ok(&json!(listed)).insert_header("etag", "\"v1\""),
    )
    .await;
    let client = client(&server);

    let alerts = client.secret_alerts(&repo(), &token()).await.unwrap();

    let places: Vec<_> = alerts
        .iter()
        .map(|alert| match &alert.kind {
            AlertKind::SecretScanning { path, line, .. } => (path.as_deref(), *line),
            AlertKind::Dependabot { .. } => panic!("unexpected kind"),
        })
        .collect();
    let mut expected: Vec<_> = cases.iter().map(|&(_, path, line)| (path, line)).collect();
    expected.push((None, None));
    assert_eq!(places, expected);

    // Con un 304 se entrega lo ya leído, también el archivo y la línea.
    server.reset().await;
    serve(
        &server,
        &format!("{BASE}/secret-scanning/alerts"),
        ResponseTemplate::new(304),
    )
    .await;
    assert_eq!(
        client.secret_alerts(&repo(), &token()).await.unwrap(),
        alerts
    );
}

#[tokio::test]
async fn a_server_that_accepts_and_says_nothing_is_slow_and_no_server_is_network() {
    let silent = raw_server("", Duration::from_secs(30)).await;
    let impatient = GitHubClient::with(Config {
        timeout: Duration::from_millis(200),
        ..silent.config()
    })
    .unwrap();
    let result = impatient.open_pull_requests(&repo(), &token()).await;
    assert_eq!(result.unwrap_err(), SLOW);

    // Un puerto sin nadie escuchando: no hay conexión.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let unreachable = GitHubClient::with(Config {
        base: Box::leak(uri.into_boxed_str()),
        insecure: true,
        ..Config::default()
    })
    .unwrap();
    let result = unreachable.open_pull_requests(&repo(), &token()).await;
    assert_eq!(result.unwrap_err(), NETWORK);
}

/// Al volver de la suspensión la primera conexión suele estar muerta: no es motivo para decir que no hay red.
#[tokio::test]
async fn a_dropped_connection_is_retried_once() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    for (drops, expected) in [(1, Ok(0)), (2, Err(NETWORK))] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let served = tokio::spawn(async move {
            for _ in 0..drops {
                let (mut dropped, _) = listener.accept().await.unwrap();
                let _ = dropped.read(&mut [0; 4096]).await.unwrap();
            }
            let (mut stream, _) = listener.accept().await.unwrap();
            let _ = stream.read(&mut [0; 4096]).await.unwrap();
            let answer =
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\n\r\n[]";
            stream.write_all(answer.as_bytes()).await.unwrap();
        });
        let client = GitHubClient::with(Config {
            base: Box::leak(uri.into_boxed_str()),
            insecure: true,
            retry_wait: Duration::from_millis(10),
            ..Config::default()
        })
        .unwrap();

        let result = client.open_pull_requests(&repo(), &token()).await;

        assert_eq!(result.map(|pulls| pulls.len()), expected);
        served.abort();
    }
}

#[tokio::test]
async fn a_link_outside_github_is_rejected() {
    let server = MockServer::start().await;
    let mut pull = pull_json(1);
    pull["html_url"] = json!("https://example.test/phishing");
    serve(&server, &format!("{BASE}/pulls"), ok(&json!([pull]))).await;

    let result = client(&server).open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), INVALID);
}

// --- Errores y límites ---

#[tokio::test]
async fn translates_every_refusal() {
    let server = MockServer::start().await;
    let off = FetchError::Unavailable;
    let denied = FetchError::NoPermission;
    for (status, message, expected) in [
        (401, "Bad credentials", UNAUTHORIZED),
        (
            403,
            "Dependabot alerts are disabled for this repository.",
            off,
        ),
        (404, "Secret scanning is disabled on this repository.", off),
        (
            403,
            "Dependabot alerts are not available for archived repositories.",
            off,
        ),
        (
            403,
            "Resource not accessible by personal access token",
            denied,
        ),
        (403, "Your account has been disabled", denied),
        (403, "This organization has disabled access", denied),
        (404, "Not Found", denied),
        (410, "Gone", denied),
        (451, "Repository access blocked", denied),
        (422, "Validation Failed", INVALID),
        (
            422,
            "No commit found for SHA: 0000000",
            FetchError::Unavailable,
        ),
        (301, "Moved Permanently", INVALID),
        (500, "Server Error", SERVER),
        (502, "", SERVER),
    ] {
        server.reset().await;
        serve(
            &server,
            &format!("{BASE}/dependabot/alerts"),
            refused(status, message),
        )
        .await;

        let result = client(&server).dependabot_alerts(&repo(), &token()).await;

        assert_eq!(result.unwrap_err(), expected, "{status} {message}");
    }
}

#[tokio::test]
async fn an_unknown_owner_is_unavailable_but_a_missing_list_is_not() {
    let server = MockServer::start().await;
    let client = client(&server);

    let unknown = client.identify("nobody", &token()).await;
    let repos = client
        .repos(&account(OwnerType::Organization, "example-org"), &token())
        .await;

    assert_eq!(unknown.unwrap_err(), FetchError::Unavailable);
    assert_eq!(repos.unwrap_err(), FetchError::NoPermission);
}

#[tokio::test]
async fn a_403_that_cannot_be_read_is_not_taken_for_lack_of_permission() {
    let cut = raw_server(
        "HTTP/1.1 403 Forbidden\r\ncontent-length: 100\r\nconnection: close\r\n\r\n{",
        Duration::ZERO,
    )
    .await;
    let client = GitHubClient::with(cut.config()).unwrap();

    let result = client.open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), NETWORK);

    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ResponseTemplate::new(403).set_body_string("<html>blocked</html>"),
    )
    .await;
    let result = self::client(&server)
        .open_pull_requests(&repo(), &token())
        .await;
    assert_eq!(result.unwrap_err(), FetchError::NoPermission);
}

#[tokio::test]
async fn after_a_rate_limit_nothing_else_is_sent_for_that_token() {
    let server = MockServer::start().await;
    let reset = "4102444800";
    let cases = [
        refused(429, "").insert_header("retry-after", "60"),
        refused(403, "You have exceeded a secondary rate limit."),
        refused(403, "You have triggered an abuse detection mechanism."),
        refused(403, "Forbidden").insert_header("retry-after", "30"),
        refused(403, "API rate limit exceeded")
            .insert_header("x-ratelimit-remaining", "0")
            .insert_header("x-ratelimit-reset", reset),
    ];
    for response in cases {
        server.reset().await;
        serve(&server, &format!("{BASE}/pulls"), response).await;
        let client = client(&server);

        for _ in 0..3 {
            let result = client.open_pull_requests(&repo(), &token()).await;
            assert_eq!(result.unwrap_err(), LIMITED);
        }
        let log = client.step_log(&repo(), JobId(1), 1, &token()).await;

        assert_eq!(log.unwrap_err(), LIMITED);
        assert_eq!(requests(&server).await.len(), 1);
    }
}

/// Adelanta el reloj de Tokio sin esperar. El resto de la prueba corre en tiempo real.
async fn later(duration: Duration) {
    tokio::time::pause();
    tokio::time::advance(duration).await;
    tokio::time::resume();
}

/// Pide, comprueba que no sale nada hasta `blocked` y que sí sale pasado `free`.
async fn assert_waits(response: ResponseTemplate, blocked: Duration, free: Duration) {
    let server = MockServer::start().await;
    serve(&server, &format!("{BASE}/pulls"), response).await;
    let client = client(&server);
    let ask = async || {
        let result = client.open_pull_requests(&repo(), &token()).await;
        assert_eq!(result.unwrap_err(), LIMITED);
        requests(&server).await.len()
    };

    assert_eq!(ask().await, 1);
    assert_eq!(ask().await, 1);
    later(blocked).await;
    assert_eq!(ask().await, 1, "sent too soon");
    later(free.saturating_sub(blocked)).await;
    assert_eq!(ask().await, 2, "still blocked");
}

#[tokio::test]
async fn a_rejection_always_waits_a_few_seconds() {
    let seconds = Duration::from_secs;
    let past = refused(403, "API rate limit exceeded")
        .insert_header("x-ratelimit-remaining", "0")
        .insert_header("x-ratelimit-reset", "1");
    let at_once = refused(429, "").insert_header("retry-after", "0");

    for response in [past, at_once] {
        assert_waits(response, seconds(3), seconds(6)).await;
    }
}

#[tokio::test]
async fn a_secondary_limit_without_a_time_waits_a_minute() {
    let seconds = Duration::from_secs;
    let response = refused(403, "You have exceeded a secondary rate limit.");

    assert_waits(response, seconds(55), seconds(62)).await;
}

#[tokio::test]
async fn no_header_blocks_for_more_than_an_hour() {
    let seconds = Duration::from_secs;
    let response = refused(429, "").insert_header("retry-after", "999999");

    assert_waits(response, seconds(3590), seconds(3605)).await;
}

#[tokio::test]
async fn the_limit_of_one_token_does_not_stop_another() {
    let server = MockServer::start().await;
    Mock::given(header(
        "authorization",
        format!("Bearer {SENTINEL}").as_str(),
    ))
    .respond_with(refused(429, "").insert_header("retry-after", "60"))
    .mount(&server)
    .await;
    serve(&server, &format!("{BASE}/pulls"), ok(&json!([]))).await;
    let client = client(&server);

    let limited = client.open_pull_requests(&repo(), &token()).await;
    let other = client
        .open_pull_requests(&repo(), &SecretString::from("another-token"))
        .await;

    assert_eq!(limited.unwrap_err(), LIMITED);
    assert_eq!(other.unwrap(), []);
}

#[tokio::test]
async fn an_exhausted_budget_delivers_the_answer_and_then_waits() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!([pull_json(1)]))
            .insert_header("x-ratelimit-remaining", "0")
            .insert_header("x-ratelimit-reset", "4102444800"),
    )
    .await;
    let client = client(&server);

    assert_eq!(
        client
            .open_pull_requests(&repo(), &token())
            .await
            .unwrap()
            .len(),
        1
    );
    let second = client.open_pull_requests(&repo(), &token()).await;

    assert_eq!(second.unwrap_err(), LIMITED);
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn disabled_features_are_remembered_for_a_while() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/secret-scanning/alerts"),
        refused(404, "Secret scanning is disabled on this repository."),
    )
    .await;
    let remembering = client(&server);
    let forgetting = GitHubClient::with(Config {
        unavailable_ttl: Duration::ZERO,
        ..config(&server)
    })
    .unwrap();

    for (client, expected) in [(&remembering, 1), (&forgetting, 3)] {
        for _ in 0..2 {
            let result = client.secret_alerts(&repo(), &token()).await;
            assert_eq!(result.unwrap_err(), FetchError::Unavailable);
        }
        assert_eq!(requests(&server).await.len(), expected);
    }
}

#[tokio::test]
async fn lack_of_permission_is_forgotten_sooner_than_a_disabled_feature() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        refused(403, "Resource not accessible"),
    )
    .await;
    serve(
        &server,
        &format!("{BASE}/secret-scanning/alerts"),
        refused(404, "Secret scanning is disabled on this repository."),
    )
    .await;
    let client = client(&server);
    let ask = async || {
        let pulls = client.open_pull_requests(&repo(), &token()).await;
        assert_eq!(pulls.unwrap_err(), FetchError::NoPermission);
        let secrets = client.secret_alerts(&repo(), &token()).await;
        assert_eq!(secrets.unwrap_err(), FetchError::Unavailable);
        requests(&server).await.len()
    };

    assert_eq!(ask().await, 2);
    later(Duration::from_mins(14)).await;
    assert_eq!(ask().await, 2);
    later(Duration::from_mins(2)).await;
    assert_eq!(ask().await, 3, "only the permission is asked again");
    later(Duration::from_mins(45)).await;
    assert_eq!(ask().await, 5);
}

#[tokio::test]
async fn redirects_of_the_api_are_not_followed() {
    let server = MockServer::start().await;
    let other = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ResponseTemplate::new(302).insert_header("location", other.uri().as_str()),
    )
    .await;

    let result = client(&server).open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), INVALID);
    assert!(requests(&other).await.is_empty());
}

#[tokio::test]
async fn bounds_the_size_and_the_time_of_a_response() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!([pull_json(1)])),
    )
    .await;
    let small = GitHubClient::with(Config {
        max_response: 16,
        ..config(&server)
    })
    .unwrap();

    let result = small.open_pull_requests(&repo(), &token()).await;
    assert_eq!(result.unwrap_err(), INVALID);

    server.reset().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!([])).set_delay(Duration::from_secs(5)),
    )
    .await;
    let impatient = GitHubClient::with(Config {
        timeout: Duration::from_millis(100),
        ..config(&server)
    })
    .unwrap();

    let result = impatient.open_pull_requests(&repo(), &token()).await;
    assert_eq!(result.unwrap_err(), SLOW);
}

/// Para lo que `wiremock` no sabe hacer mal: responde siempre `response` tal cual, tras `delay`, y cierra.
struct Raw {
    uri: &'static str,
    /// Máximo de peticiones esperando respuesta a la vez.
    peak: Arc<AtomicUsize>,
}

impl Raw {
    fn config(&self) -> Config {
        Config {
            base: self.uri,
            insecure: true,
            ..Config::default()
        }
    }
}

async fn raw_server(response: &str, delay: Duration) -> Raw {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    let peak = Arc::new(AtomicUsize::new(0));
    let (response, seen) = (response.to_owned(), Arc::clone(&peak));
    tokio::spawn(async move {
        let waiting = Arc::new(AtomicUsize::new(0));
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let (response, waiting, seen) =
                (response.clone(), Arc::clone(&waiting), Arc::clone(&seen));
            tokio::spawn(async move {
                let mut request = [0; 4096];
                assert!(stream.read(&mut request).await.unwrap() > 0);
                seen.fetch_max(waiting.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                tokio::time::sleep(delay).await;
                waiting.fetch_sub(1, Ordering::SeqCst);
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            });
        }
    });
    Raw {
        uri: Box::leak(uri.into_boxed_str()),
        peak,
    }
}

#[tokio::test]
async fn the_size_is_bounded_without_a_content_length() {
    // JSON válido de 100 bytes, en trozos.
    let body = format!("[{}]", " ".repeat(98));
    let chunked = format!(
        "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n64\r\n{body}\r\n0\r\n\r\n"
    );
    let server = raw_server(&chunked, Duration::ZERO).await;
    for (max_response, expected) in [(100, Ok(Vec::new())), (99, Err(INVALID))] {
        let client = GitHubClient::with(Config {
            max_response,
            ..server.config()
        })
        .unwrap();

        let result = client.open_pull_requests(&repo(), &token()).await;

        assert_eq!(result, expected, "{max_response}");
    }
}

#[tokio::test]
async fn requests_at_once_are_bounded() {
    let empty = "HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n[]";
    let server = raw_server(empty, Duration::from_millis(100)).await;
    let client = GitHubClient::with(server.config()).unwrap();
    let ask = || async { client.open_pull_requests(&repo(), &token()).await.unwrap() };

    tokio::join!(ask(), ask(), ask(), ask(), ask(), ask(), ask(), ask());

    assert_eq!(
        server.peak.load(Ordering::SeqCst),
        super::transport::CONCURRENCY
    );
}

#[tokio::test]
async fn the_cache_is_bounded_by_what_it_keeps_not_by_what_it_receives() {
    let server = MockServer::start().await;
    let mut pull = pull_json(1);
    pull["ignored_by_the_client"] = json!("x".repeat(100_000));
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!([pull])).insert_header("etag", "\"v1\""),
    )
    .await;

    // Cabe de sobra lo que se lee de un cuerpo de 100 KB; en 400 bytes, ni eso.
    for (cache_bytes, revalidates) in [(4096, true), (400, false)] {
        let client = GitHubClient::with(Config {
            cache_bytes,
            ..config(&server)
        })
        .unwrap();
        client.open_pull_requests(&repo(), &token()).await.unwrap();
        client.open_pull_requests(&repo(), &token()).await.unwrap();

        let sent = requests(&server).await;
        let second = sent.last().unwrap();
        assert_eq!(second.headers.contains_key("if-none-match"), revalidates);
    }
}

#[tokio::test]
async fn a_304_without_link_keeps_the_next_page() {
    let server = MockServer::start().await;
    let route = format!("{BASE}/pulls");
    Mock::given(path(route.as_str()))
        .and(query_param("page", "2"))
        .respond_with(ok(&json!([pull_json(2)])))
        .mount(&server)
        .await;
    Mock::given(path(route.as_str()))
        .and(header("if-none-match", "\"v1\""))
        .respond_with(ResponseTemplate::new(304))
        .mount(&server)
        .await;
    serve(
        &server,
        &route,
        ok(&json!([pull_json(1)]))
            .insert_header("etag", "\"v1\"")
            .insert_header("link", link(&server, &format!("{route}?page=2")).as_str()),
    )
    .await;
    let client = client(&server);

    for _ in 0..2 {
        let pulls = client.open_pull_requests(&repo(), &token()).await.unwrap();
        assert_eq!(pulls.len(), 2);
    }
}

#[tokio::test]
async fn the_next_page_may_come_in_a_second_link_header() {
    let server = MockServer::start().await;
    let route = format!("{BASE}/pulls");
    Mock::given(path(route.as_str()))
        .and(query_param("page", "2"))
        .respond_with(ok(&json!([pull_json(2)])))
        .mount(&server)
        .await;
    serve(
        &server,
        &route,
        ok(&json!([pull_json(1)]))
            .append_header(
                "link",
                format!("<{}/x>; rel=\"last\"", server.uri()).as_str(),
            )
            .append_header(
                "link",
                format!("<{}{route}?page=2>; REL=Next", server.uri()).as_str(),
            ),
    )
    .await;

    let pulls = client(&server)
        .open_pull_requests(&repo(), &token())
        .await
        .unwrap();

    assert_eq!(pulls.len(), 2);

    server.reset().await;
    serve(
        &server,
        &route,
        ok(&json!([])).insert_header("link", "garbage"),
    )
    .await;
    let result = client(&server).open_pull_requests(&repo(), &token()).await;
    assert_eq!(result.unwrap_err(), INVALID);
}

#[tokio::test]
async fn a_body_that_is_not_the_expected_json_is_invalid() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        ok(&json!({ "surprise": true })),
    )
    .await;

    let result = client(&server).open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), INVALID);
}

#[tokio::test]
async fn production_only_speaks_https() {
    let server = MockServer::start().await;
    let strict = GitHubClient::with(Config {
        insecure: false,
        ..config(&server)
    })
    .unwrap();

    let result = strict.open_pull_requests(&repo(), &token()).await;

    assert_eq!(result.unwrap_err(), NETWORK);
    assert!(requests(&server).await.is_empty());
    assert_eq!(Config::default().base, "https://api.github.com");
    assert!(!Config::default().insecure);
    assert!(GitHubClient::new().is_ok());
}

#[tokio::test]
async fn names_cannot_inject_a_path() {
    let server = MockServer::start().await;
    let client = client(&server);
    for (owner, name) in [
        ("example-org", ".."),
        ("example-org", "a/../../user"),
        ("example-org", "a?b=c"),
        ("..", "x"),
        ("a.b", "x"),
        ("", "x"),
    ] {
        let bad = Repo {
            owner: owner.to_owned(),
            name: name.to_owned(),
            ..repo()
        };
        let result = client.open_pull_requests(&bad, &token()).await;
        assert_eq!(result.unwrap_err(), INVALID, "{owner}/{name}");
    }
    let identity = client.identify("../user", &token()).await;
    assert_eq!(identity.unwrap_err(), FetchError::Unavailable);
    let listed = client
        .repos(&account(OwnerType::Organization, "a/b"), &token())
        .await;
    assert_eq!(listed.unwrap_err(), INVALID);
    assert!(requests(&server).await.is_empty());
}

// --- Identidad ---

async fn serve_owner(server: &MockServer, login: &str, kind: &str, response: ResponseTemplate) {
    let body = json!({ "id": 42, "login": login, "type": kind });
    serve(
        server,
        &format!("/users/{login}"),
        response.set_body_json(body),
    )
    .await;
}

#[tokio::test]
async fn identifies_a_user_with_the_token_expiry() {
    let server = MockServer::start().await;
    serve_owner(
        &server,
        "example-user",
        "User",
        ResponseTemplate::new(200)
            .insert_header("etag", "\"u\"")
            .insert_header(
                "github-authentication-token-expiration",
                "2027-03-27 20:09:32 UTC",
            ),
    )
    .await;
    serve(&server, "/user", ok(&json!({ "login": "Example-User" }))).await;

    let identity = client(&server)
        .identify("example-user", &token())
        .await
        .unwrap();

    assert_eq!(identity.id, AccountId(42));
    assert_eq!(identity.owner_type, OwnerType::User);
    assert_eq!(identity.access, AccessState::Granted);
    assert_eq!(identity.expires_at, Some(Timestamp(1_806_178_172)));
}

#[tokio::test]
async fn the_expiry_survives_a_304_and_may_be_absent() {
    let server = MockServer::start().await;
    Mock::given(path("/users/example-user"))
        .and(header("if-none-match", "\"u\""))
        .respond_with(ResponseTemplate::new(304))
        .mount(&server)
        .await;
    serve_owner(
        &server,
        "example-user",
        "User",
        ResponseTemplate::new(200)
            .insert_header("etag", "\"u\"")
            .insert_header(
                "github-authentication-token-expiration",
                "2027-03-27 15:09:32 -0500",
            ),
    )
    .await;
    serve(&server, "/user", ok(&json!({ "login": "example-user" }))).await;
    let client = client(&server);

    client.identify("example-user", &token()).await.unwrap();
    let again = client.identify("example-user", &token()).await.unwrap();
    assert_eq!(again.expires_at, Some(Timestamp(1_806_178_172)));

    server.reset().await;
    serve_owner(&server, "other", "User", ResponseTemplate::new(200)).await;
    serve(&server, "/user", ok(&json!({ "login": "other" }))).await;
    let without = client.identify("other", &token()).await.unwrap();
    assert_eq!(without.expires_at, None);
}

#[tokio::test]
async fn a_token_of_another_user_has_no_permission() {
    let server = MockServer::start().await;
    serve_owner(&server, "example-user", "User", ResponseTemplate::new(200)).await;
    serve(&server, "/user", ok(&json!({ "login": "someone-else" }))).await;

    let result = client(&server).identify("example-user", &token()).await;

    assert_eq!(result.unwrap_err(), FetchError::NoPermission);
}

#[tokio::test]
async fn an_organization_without_visible_private_repositories_is_pending() {
    let server = MockServer::start().await;
    for (repos, access) in [
        (json!([]), AccessState::PendingApproval),
        (
            json!([repo_json(1, "example-org", "one", "private")]),
            AccessState::Granted,
        ),
    ] {
        server.reset().await;
        serve_owner(
            &server,
            "example-org",
            "Organization",
            ResponseTemplate::new(200),
        )
        .await;
        serve(&server, "/orgs/example-org/repos", ok(&repos)).await;

        let identity = client(&server)
            .identify("example-org", &token())
            .await
            .unwrap();

        assert_eq!(identity.owner_type, OwnerType::Organization);
        assert_eq!(identity.access, access);
        assert_eq!(
            requests(&server).await[1].url.query(),
            Some("type=private&per_page=1")
        );
    }
}

#[tokio::test]
async fn readable_data_is_what_a_sample_repository_answers() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/orgs/example-org/repos",
        ok(&json!([
            repo_json(1, "example-org", "public-one", "public"),
            repo_json(2, "example-org", "private-one", "private"),
        ])),
    )
    .await;
    let private = "/repos/example-org/private-one";
    let public = "/repos/example-org/public-one";
    // Dependabot está desactivado en el privado: decide el siguiente.
    serve(
        &server,
        &format!("{private}/dependabot/alerts"),
        refused(403, "Dependabot alerts are disabled for this repository."),
    )
    .await;
    serve(
        &server,
        &format!("{public}/dependabot/alerts"),
        ok(&json!([])),
    )
    .await;
    serve(
        &server,
        &format!("{private}/secret-scanning/alerts"),
        refused(403, "Resource not accessible by personal access token"),
    )
    .await;
    serve(&server, &format!("{private}/pulls"), ok(&json!([]))).await;
    serve(
        &server,
        &format!("{private}/actions/runs"),
        ok(&json!({ "total_count": 0, "workflow_runs": [] })),
    )
    .await;
    // Los despliegues no responden en ninguna muestra (404): no se dan por legibles.
    let client = client(&server);
    let identity = pluton_application::ports::Identity {
        id: AccountId(42),
        owner: "example-org".to_owned(),
        owner_type: OwnerType::Organization,
        expires_at: None,
        access: AccessState::Granted,
    };

    let readable = client
        .readable(&identity, &token(), &LabelRules::default())
        .await
        .unwrap();

    assert_eq!(
        readable,
        [
            Resource::Repos,
            Resource::DependabotAlerts,
            Resource::PullRequests,
            Resource::Runs
        ]
    );
    let sent = requests(&server).await;
    assert!(sent.len() <= 1 + 5 * 3);
    let probes: Vec<_> = sent
        .iter()
        .filter(|r| r.url.path().ends_with("/secret-scanning/alerts"))
        .collect();
    assert!(!probes.is_empty());
    for probe in probes {
        assert_eq!(probe.url.query(), Some("per_page=1&hide_secret=true"));
    }

    server.reset().await;
    serve(
        &server,
        "/orgs/example-org/repos",
        ok(&json!([repo_json(
            2,
            "example-org",
            "private-one",
            "private"
        )])),
    )
    .await;
    serve(
        &server,
        &format!("{private}/dependabot/alerts"),
        refused(500, ""),
    )
    .await;
    let failed = client
        .readable(
            &identity,
            &SecretString::from("other"),
            &LabelRules::default(),
        )
        .await;
    assert_eq!(failed.unwrap_err(), SERVER);
}

// --- CI ---

#[tokio::test]
async fn numbered_dependabot_updates_are_the_same_workflow() {
    let server = MockServer::start().await;
    let run = |id: u64, name: &str, event: &str| {
        json!({
            "id": id, "name": name, "head_branch": "main", "head_sha": "abc", "event": event,
            "actor": { "login": "dependabot[bot]" }, "status": "completed", "conclusion": "success",
            "html_url": "https://github.com/example-org/example.project/actions/runs/1"
        })
    };
    serve(
        &server,
        &format!("{BASE}/actions/runs"),
        ok(&json!({ "total_count": 4, "workflow_runs": [
            run(1, "cargo in /. - Update #101", "dynamic"),
            run(2, "cargo in /. - Update #202", "dynamic"),
            run(3, "Docs - Update #3", "push"),
            run(4, "Docs - Update #v3", "dynamic"),
        ]})),
    )
    .await;

    let runs = client(&server).runs(&repo(), &token()).await.unwrap();

    let workflows: Vec<_> = runs.iter().map(|run| run.workflow.as_str()).collect();
    assert_eq!(
        workflows,
        [
            "cargo in /.",
            "cargo in /.",
            "Docs - Update #3",
            "Docs - Update #v3"
        ]
    );
}

#[tokio::test]
async fn reads_runs_tolerating_unknown_values() {
    let server = MockServer::start().await;
    let run = |id: u64, status: &str, conclusion: Option<&str>| {
        json!({
            "id": id, "name": "build", "head_branch": "main", "head_sha": "abc", "event": "push",
            "actor": { "login": "someone" }, "status": status, "conclusion": conclusion,
            "run_started_at": NOW, "updated_at": "2026-12-27T10:01:00Z",
            "html_url": "https://github.com/example-org/example.project/actions/runs/1"
        })
    };
    serve(
        &server,
        &format!("{BASE}/actions/runs"),
        ok(&json!({ "total_count": 9, "workflow_runs": [
            run(1, "completed", Some("success")),
            run(2, "completed", Some("something-new")),
            run(3, "completed", None),
            run(4, "in_progress", None),
            run(5, "waiting", None),
            run(6, "requested", None),
            run(7, "something-new", Some("failure")),
            run(8, "something-new", None),
            run(9, "completed", Some("timed_out")),
        ]})),
    )
    .await;

    let runs = client(&server).runs(&repo(), &token()).await.unwrap();

    let statuses: Vec<_> = runs.iter().map(|run| run.status).collect();
    assert_eq!(
        statuses,
        [
            RunStatus::Completed(Conclusion::Success),
            RunStatus::Completed(Conclusion::Neutral),
            RunStatus::Completed(Conclusion::Neutral),
            RunStatus::InProgress,
            RunStatus::Waiting,
            RunStatus::Queued,
            RunStatus::Completed(Conclusion::Failure),
            RunStatus::Queued,
            RunStatus::Completed(Conclusion::TimedOut),
        ]
    );
    assert_eq!(runs[0].ended_at, Some(Timestamp(1_798_365_660)));
    assert_eq!(runs[3].ended_at, None);
}

#[tokio::test]
async fn reads_jobs_with_their_steps_and_where_they_run() {
    let server = MockServer::start().await;
    let job = |id: u64, runner: Option<&str>, group: Option<&str>, labels: &[&str]| {
        json!({
            "id": id, "run_id": 5, "name": "test", "status": "in_progress", "conclusion": null,
            "started_at": NOW, "completed_at": null, "runner_name": runner,
            "runner_group_name": group, "labels": labels,
            "steps": [{ "number": 1, "name": "Checkout", "status": "completed",
                        "conclusion": "success", "started_at": NOW, "completed_at": NOW }]
        })
    };
    serve(
        &server,
        &format!("{BASE}/actions/runs/5/jobs"),
        ok(&json!({ "total_count": 5, "jobs": [
            job(1, Some("GitHub Actions 2"), Some("GitHub Actions"), &["ubuntu-24.04"]),
            job(2, Some("example-runner"), Some("Default"), &["self-hosted", "linux"]),
            job(3, Some("example-runner"), Some("Default"), &["my-label"]),
            job(4, None, None, &["ubuntu-latest"]),
            job(5, None, None, &["my-label"]),
        ]})),
    )
    .await;

    let jobs = client(&server)
        .jobs(&repo(), RunId(5), &token())
        .await
        .unwrap();

    let origins: Vec<_> = jobs.iter().map(|job| job.origin).collect();
    assert_eq!(
        origins,
        [
            RunnerOrigin::GitHubHosted,
            RunnerOrigin::SelfHosted,
            RunnerOrigin::SelfHosted,
            RunnerOrigin::GitHubHosted,
            RunnerOrigin::SelfHosted,
        ]
    );
    assert_eq!(
        jobs[0].steps[0].status,
        RunStatus::Completed(Conclusion::Success)
    );
    assert_eq!(jobs[3].runner, None);
}

#[tokio::test]
async fn fewer_jobs_than_the_total_are_an_error() {
    let server = MockServer::start().await;
    let job = json!({ "id": 1, "run_id": 5, "name": "test" });
    serve(
        &server,
        &format!("{BASE}/actions/runs/5/jobs"),
        ok(&json!({ "total_count": 2, "jobs": [job] })),
    )
    .await;

    let result = client(&server).jobs(&repo(), RunId(5), &token()).await;

    assert_eq!(result.unwrap_err(), INVALID);
}

fn log_route() -> String {
    format!("{BASE}/actions/jobs/9/steps/2/logs")
}

#[tokio::test]
async fn a_step_log_is_downloaded_without_the_token() {
    let server = MockServer::start().await;
    let storage = MockServer::start().await;
    serve(
        &server,
        &log_route(),
        ResponseTemplate::new(302).insert_header(
            "location",
            format!("{}/blob?sig=signed", storage.uri()).as_str(),
        ),
    )
    .await;
    serve(
        &storage,
        "/blob",
        ResponseTemplate::new(200).set_body_string("line 1\nline 2\n"),
    )
    .await;

    let log = client(&server)
        .step_log(&repo(), JobId(9), 2, &token())
        .await
        .unwrap();

    assert_eq!(
        (log.text.as_str(), log.truncated),
        ("line 1\nline 2\n", false)
    );
    assert!(
        requests(&server).await[0]
            .headers
            .contains_key("authorization")
    );
    let download = &requests(&storage).await[0];
    assert_eq!(download.method.as_str(), "GET");
    assert!(!download.headers.contains_key("authorization"));
    assert!(!download.headers.contains_key("referer"));
    assert!(!format!("{download:?}").contains(SENTINEL));
}

#[tokio::test]
async fn a_step_log_that_cannot_be_delivered() {
    let server = MockServer::start().await;
    let storage = MockServer::start().await;
    let client = GitHubClient::with(Config {
        max_log: 8,
        max_log_download: 8,
        ..config(&server)
    })
    .unwrap();
    let redirect = ResponseTemplate::new(302)
        .insert_header("location", format!("{}/blob", storage.uri()).as_str());
    let text = |status: u16, body: &str| ResponseTemplate::new(status).set_body_string(body);
    for (api, blob, expected) in [
        // El paso en marcha.
        (refused(404, "Not Found"), None, FetchError::Unavailable),
        (
            refused(403, "Resource not accessible"),
            None,
            FetchError::NoPermission,
        ),
        (
            redirect.clone(),
            Some(text(404, "")),
            FetchError::Unavailable,
        ),
        (redirect.clone(), Some(text(403, "")), SERVER),
        (
            redirect.clone(),
            Some(text(200, "much too long")),
            FetchError::Unavailable,
        ),
        // Sin encadenar redirecciones.
        (
            redirect,
            Some(ResponseTemplate::new(302).insert_header("location", "/elsewhere")),
            SERVER,
        ),
        (ResponseTemplate::new(302), None, INVALID),
        // Caducado.
        (refused(410, "Gone"), None, FetchError::Unavailable),
    ] {
        server.reset().await;
        storage.reset().await;
        serve(&server, &log_route(), api).await;
        if let Some(blob) = blob {
            serve(&storage, "/blob", blob).await;
        }

        let result = client.step_log(&repo(), JobId(9), 2, &token()).await;

        assert_eq!(result.unwrap_err(), expected);
    }

    server.reset().await;
    serve(&server, &log_route(), text(200, "direct")).await;
    let direct = client.step_log(&repo(), JobId(9), 2, &token()).await;
    assert_eq!(direct.unwrap().text, "direct");
}

#[tokio::test]
async fn a_long_log_keeps_its_end_from_a_whole_line_and_says_so() {
    let server = MockServer::start().await;
    let client = GitHubClient::with(Config {
        max_log: 12,
        ..config(&server)
    })
    .unwrap();
    let job_route = format!("{BASE}/actions/jobs/9/logs");
    for (body, kept) in [
        ("first line\nsecond\nlast\n", "second\nlast\n"),
        // Sin un salto de línea aprovechable no se corta un carácter por la mitad.
        ("ááááááá!", "ááááá!"),
        ("0123456789abcdef\n", "56789abcdef\n"),
    ] {
        server.reset().await;
        serve(
            &server,
            &job_route,
            ResponseTemplate::new(200).set_body_string(body),
        )
        .await;

        let log = client.job_log(&repo(), JobId(9), &token()).await.unwrap();

        assert_eq!((log.text.as_str(), log.truncated), (kept, true), "{body}");
    }
}

/// Sin `Content-Length` no se sabe el tamaño de antemano: se corta mientras se descarga.
#[tokio::test]
async fn a_log_of_unknown_length_stops_at_the_download_limit() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0_u8; 4096];
        assert!(std::io::Read::read(&mut stream, &mut request).unwrap() > 0);
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n\
                  10\r\n0123456789abcdef\r\n0\r\n\r\n",
            )
            .unwrap();
    });
    let client = GitHubClient::with(Config {
        base: Box::leak(format!("http://{address}").into_boxed_str()),
        insecure: true,
        max_log: 8,
        max_log_download: 8,
        ..Config::default()
    })
    .unwrap();

    let result = client.job_log(&repo(), JobId(9), &token()).await;

    assert_eq!(result.unwrap_err(), FetchError::Unavailable);
    serving.join().unwrap();
}

/// Una página de ejecuciones terminadas, o en marcha si `status` lo dice.
fn runs_page(ids: &[u64], branch: &str, status: &str) -> Value {
    let runs: Vec<Value> = ids
        .iter()
        .map(|id| {
            json!({
                "id": id, "name": "build", "head_branch": branch, "head_sha": "abc", "event": "push",
                "status": status, "conclusion": (status == "completed").then_some("failure"),
                "html_url": "https://github.com/example-org/example.project/actions/runs/1"
            })
        })
        .collect();
    json!({ "workflow_runs": runs })
}

/// La lista reciente (con más páginas) y la de la rama principal, ambas con `ETag`.
async fn serve_runs(server: &MockServer, recent: (&str, &[u64]), branch: (&[u64], &str)) {
    server.reset().await;
    let route = format!("{BASE}/actions/runs");
    let next = format!("<{}{route}?page=2>; rel=\"next\"", server.uri());
    let (etag, ids) = recent;
    let answer = |etag: String, body: Value, link: Option<String>| {
        move |request: &Request| {
            if request
                .headers
                .get("if-none-match")
                .is_some_and(|sent| sent.as_bytes() == etag.as_bytes())
            {
                return ResponseTemplate::new(304);
            }
            let response = ok(&body).insert_header("etag", etag.as_str());
            match &link {
                Some(link) => response.insert_header("link", link.as_str()),
                None => response,
            }
        }
    };
    Mock::given(method("GET"))
        .and(path(route.clone()))
        .and(query_param("branch", "main"))
        .respond_with(answer(
            format!("\"{:?}{}\"", branch.0, branch.1),
            runs_page(branch.0, "main", branch.1),
            None,
        ))
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(answer(
            format!("\"{etag}\""),
            runs_page(ids, "feature/sample", "completed"),
            Some(next),
        ))
        .mount(server)
        .await;
}

fn branch_requests(all: &[Request]) -> usize {
    all.iter()
        .filter(|request| request.url.query_pairs().any(|(name, _)| name == "branch"))
        .count()
}

async fn run_ids(client: &GitHubClient) -> Vec<u64> {
    let runs = client.runs(&repo(), &token()).await.unwrap();
    runs.iter().map(|run| run.id.0).collect()
}

#[tokio::test]
async fn the_main_branch_is_read_apart_when_the_recent_runs_do_not_fit() {
    let server = MockServer::start().await;
    let client = client(&server);
    serve_runs(&server, ("a", &[9, 8]), (&[8, 1], "completed")).await;

    // La ejecución 1, rota en la rama principal, no está entre las recientes. Sin repetir la 8.
    assert_eq!(run_ids(&client).await, [9, 8, 1]);
    assert_eq!(branch_requests(&requests(&server).await), 1);
    // Sin cambios no se vuelve a pedir: solo la revalidación de las recientes.
    assert_eq!(run_ids(&client).await, [9, 8, 1]);
    assert_eq!(requests(&server).await.len(), 3);

    // Pasado el plazo se pregunta, aunque las recientes no cambien.
    later(Duration::from_mins(16)).await;
    run_ids(&client).await;
    assert_eq!(branch_requests(&requests(&server).await), 2);

    // Y en cuanto cambian las recientes.
    serve_runs(&server, ("b", &[10, 9]), (&[10, 1], "completed")).await;
    assert_eq!(run_ids(&client).await, [10, 9, 1]);
    assert_eq!(branch_requests(&requests(&server).await), 1);
}

#[tokio::test]
async fn an_unfinished_run_of_the_main_branch_is_always_asked_again() {
    let server = MockServer::start().await;
    let client = client(&server);
    serve_runs(&server, ("a", &[9]), (&[1], "in_progress")).await;

    run_ids(&client).await;
    run_ids(&client).await;

    assert_eq!(branch_requests(&requests(&server).await), 2);
}

#[tokio::test]
async fn runs_that_fit_in_one_page_need_no_second_request() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/actions/runs"),
        ok(&runs_page(&[1], "feature/sample", "completed")),
    )
    .await;

    assert_eq!(run_ids(&client(&server)).await, [1]);
    assert_eq!(requests(&server).await.len(), 1);
}

// --- Despliegues ---

fn deployment(id: u64, environment: &str, minute: u32) -> Value {
    json!({
        "id": id, "environment": environment, "ref": "v", "creator": { "login": "someone" },
        "created_at": format!("2026-12-27T10:{minute:02}:00Z")
    })
}

fn transient(mut deployment: Value) -> Value {
    deployment["transient_environment"] = json!(true);
    deployment
}

async fn serve_status(server: &MockServer, id: u64, state: &str) {
    serve(
        server,
        &format!("{BASE}/deployments/{id}/statuses"),
        ok(&json!([{ "state": state }])),
    )
    .await;
}

/// Todos los estados que no se hayan definido antes.
async fn serve_other_statuses(server: &MockServer, state: &str) {
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex("/statuses$"))
        .respond_with(ok(&json!([{ "state": state }])))
        .mount(server)
        .await;
}

async fn states(client: &GitHubClient) -> Result<Vec<(u64, DeploymentState)>, FetchError> {
    let deployments = client.deployments(&repo(), &token()).await?;
    Ok(deployments.iter().map(|d| (d.id.0, d.state)).collect())
}

#[tokio::test]
async fn deployments_stop_at_the_latest_result_of_each_environment() {
    let server = MockServer::start().await;
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let mut with_sha = deployment(3, "production", 3);
    with_sha["ref"] = json!(sha);
    serve(
        &server,
        &format!("{BASE}/deployments"),
        ok(&json!([
            deployment(1, "production", 1),
            deployment(2, "production", 2),
            with_sha,
            deployment(4, "staging", 4),
            transient(deployment(5, "preview", 5)),
            transient(deployment(6, "preview", 6)),
            transient(deployment(7, "preview", 7)),
            transient(deployment(8, "preview", 8)),
        ])),
    )
    .await;
    for (id, state) in [
        (3, "in_progress"),
        (2, "failure"),
        (6, "something-new"),
        (7, "queued"),
        (8, "in_progress"),
    ] {
        serve_status(&server, id, state).await;
    }
    serve(
        &server,
        &format!("{BASE}/deployments/4/statuses"),
        ok(&json!([])),
    )
    .await;

    let deployments = client(&server)
        .deployments(&repo(), &token())
        .await
        .unwrap();

    let read: Vec<_> = deployments
        .iter()
        .map(|d| (d.id.0, d.version.as_str(), d.state))
        .collect();
    assert_eq!(
        read,
        [
            (3, "0123456", DeploymentState::InProgress),
            (2, "v", DeploymentState::Failure),
            (4, "v", DeploymentState::Pending),
            (8, "v", DeploymentState::InProgress),
            (7, "v", DeploymentState::Queued),
            (6, "v", DeploymentState::Pending),
        ]
    );
    assert_eq!(
        deployments[0].url.as_str(),
        "https://github.com/example-org/example.project/deployments"
    );
}

/// Un proyecto abandonado: GitHub deja todos sus despliegues como inactivos.
#[tokio::test]
async fn an_environment_with_only_retired_deployments_is_not_an_error() {
    let server = MockServer::start().await;
    let retired: Vec<Value> = (1..=14).map(|n| deployment(n, "production", 1)).collect();
    serve(&server, &format!("{BASE}/deployments"), ok(&json!(retired))).await;
    serve_other_statuses(&server, "inactive").await;

    assert_eq!(
        states(&client(&server)).await.unwrap(),
        [(14, DeploymentState::Inactive)]
    );
}

#[tokio::test]
async fn a_missing_status_skips_only_that_deployment() {
    let server = MockServer::start().await;
    serve(
        &server,
        &format!("{BASE}/deployments"),
        ok(&json!([
            deployment(1, "production", 9),
            deployment(2, "production", 2),
            deployment(3, "staging", 3),
        ])),
    )
    .await;
    serve(
        &server,
        &format!("{BASE}/deployments/1/statuses"),
        refused(404, "Not Found"),
    )
    .await;
    serve_other_statuses(&server, "success").await;

    let read = states(&client(&server)).await.unwrap();

    assert_eq!(
        read,
        [(2, DeploymentState::Success), (3, DeploymentState::Success)]
    );
}

#[tokio::test]
async fn a_status_error_never_marks_the_repository_as_without_deployments() {
    let server = MockServer::start().await;
    let route = format!("{BASE}/deployments/1/statuses");
    for (response, expected) in [
        (
            refused(403, "Deployments are disabled for this repository."),
            Ok(Vec::new()),
        ),
        (
            refused(403, "Resource not accessible"),
            Err(FetchError::NoPermission),
        ),
        (refused(500, ""), Err(SERVER)),
    ] {
        server.reset().await;
        serve(
            &server,
            &format!("{BASE}/deployments"),
            ok(&json!([deployment(1, "production", 1)])),
        )
        .await;
        serve(&server, &route, response).await;

        assert_eq!(states(&client(&server)).await, expected);
    }
}

#[tokio::test]
async fn production_is_resolved_before_newer_temporary_environments() {
    let server = MockServer::start().await;
    let mut live = deployment(100, "live", 0);
    live["production_environment"] = json!(true);
    let mut many: Vec<Value> = (1..=30)
        .map(|id| transient(deployment(id, &format!("pr-{id}"), 30)))
        .collect();
    many.push(deployment(200, "staging", 1));
    many.push(live);
    serve(&server, &format!("{BASE}/deployments"), ok(&json!(many))).await;
    serve_status(&server, 100, "failure").await;
    serve_other_statuses(&server, "pending").await;

    let read = states(&client(&server)).await;

    // «staging» queda sin resultado, pero se consultó todo lo suyo.
    let read = read.unwrap();
    assert_eq!(read.len(), 20);
    assert_eq!(
        read[..2],
        [
            (100, DeploymentState::Failure),
            (200, DeploymentState::Pending)
        ]
    );
    assert_eq!(requests(&server).await.len(), 21);
}

/// Una primera página sin producción, con más páginas detrás.
async fn serve_truncated_list(server: &MockServer, listed: &Value) {
    Mock::given(path(format!("{BASE}/deployments")))
        .and(query_param_is_missing("environment"))
        .and(query_param("per_page", "100"))
        .respond_with(ok(listed).insert_header(
            "link",
            link(server, &format!("{BASE}/deployments?page=2")).as_str(),
        ))
        .mount(server)
        .await;
}

#[tokio::test]
async fn an_old_production_failure_is_looked_for_beyond_the_first_page() {
    let server = MockServer::start().await;
    serve_truncated_list(&server, &json!([deployment(1, "staging", 9)])).await;
    Mock::given(path(format!("{BASE}/deployments")))
        .and(query_param("environment", "production"))
        .respond_with(ok(&json!([deployment(2, "production", 1)])))
        .mount(&server)
        .await;
    serve_status(&server, 1, "success").await;
    serve_status(&server, 2, "failure").await;

    let read = states(&client(&server)).await.unwrap();

    assert_eq!(
        read,
        [(2, DeploymentState::Failure), (1, DeploymentState::Success)]
    );
}

#[tokio::test]
async fn an_unresolved_environment_with_more_pages_is_an_error_unless_temporary() {
    let server = MockServer::start().await;
    let production = deployment(2, "production", 1);
    for (listed, expected) in [
        (deployment(1, "staging", 9), Err(INVALID)),
        (
            transient(deployment(1, "preview", 9)),
            Ok(vec![
                (2, DeploymentState::Success),
                (1, DeploymentState::Pending),
            ]),
        ),
    ] {
        server.reset().await;
        serve_truncated_list(&server, &json!([listed, production])).await;
        serve_status(&server, 2, "success").await;
        serve_status(&server, 1, "pending").await;

        assert_eq!(states(&client(&server)).await, expected);
        // Producción ya estaba en la primera página: no hay consulta aparte.
        assert_eq!(requests(&server).await.len(), 3);
    }
}

#[tokio::test]
async fn a_failure_hidden_by_the_limit_per_environment_is_an_error() {
    let server = MockServer::start().await;
    for (temporary, expected) in [(false, Err(INVALID)), (true, Ok(3))] {
        server.reset().await;
        let list: Vec<Value> = (1..=4)
            .map(|id| {
                let mut deployment = deployment(u64::from(id), "staging", id);
                deployment["transient_environment"] = json!(temporary);
                deployment
            })
            .collect();
        serve(&server, &format!("{BASE}/deployments"), ok(&json!(list))).await;
        serve_status(&server, 1, "failure").await;
        serve_other_statuses(&server, "pending").await;

        let read = states(&client(&server)).await.map(|read| read.len());

        assert_eq!(read, expected, "{temporary}");
        assert_eq!(requests(&server).await.len(), 4);
    }
}

#[tokio::test]
async fn deployment_statuses_are_bounded_per_repository() {
    let server = MockServer::start().await;
    for (temporary, expected) in [(true, Ok(20)), (false, Err(INVALID))] {
        server.reset().await;
        let many: Vec<Value> = (1..=30)
            .map(|id| {
                let mut deployment = deployment(id, &format!("env-{id}"), 1);
                deployment["transient_environment"] = json!(temporary);
                deployment
            })
            .collect();
        serve(&server, &format!("{BASE}/deployments"), ok(&json!(many))).await;
        serve_other_statuses(&server, "success").await;

        let read = states(&client(&server)).await.map(|read| read.len());

        assert_eq!(read, expected, "{temporary}");
        assert_eq!(requests(&server).await.len(), 21);
    }
}

// --- Por dónde se sale y el token ---

/// Todo lo que lee solo sabe `GET`, y se escribe por una única puerta que solo usa `write.rs`.
#[test]
fn the_source_only_writes_through_its_closed_list() {
    let readers = [
        include_str!("../github.rs"),
        include_str!("audit.rs"),
        include_str!("cache.rs"),
        include_str!("details.rs"),
        include_str!("diff.rs"),
        include_str!("dto.rs"),
        include_str!("insight.rs"),
        include_str!("profile.rs"),
        include_str!("redact.rs"),
        include_str!("sources.rs"),
        include_str!("time.rs"),
        include_str!("workflow.rs"),
    ]
    .concat()
        // Guardar en la caché de avisos no es una petición.
        + &include_str!("advisories.rs").replace(".advisories.put(", "");
    // `MergeMethod` es cómo se fusiona, no un verbo.
    let writer = &include_str!("write.rs").replace("MergeMethod::", "");
    let transport = include_str!("transport.rs");
    for forbidden in [
        ".post(",
        ".put(",
        ".patch(",
        ".delete(",
        ".head(",
        ".execute(",
        "Method::DELETE",
        "from_bytes(",
    ] {
        for code in [readers.as_str(), writer.as_str(), transport] {
            assert!(!code.contains(forbidden), "{forbidden}");
        }
    }
    for only_in_transport in [".request(", "Method::"] {
        assert!(!readers.contains(only_in_transport) && !writer.contains(only_in_transport));
    }
    for only_to_write in [".change(", "Verb::"] {
        assert!(!readers.contains(only_to_write), "{only_to_write}");
    }
    assert_eq!(writer.matches(".change(").count(), 1);
    // Dos puertas de salida: la de leer, con el método fijado, y la de escribir.
    assert_eq!(transport.matches(".request(").count(), 2);
    assert_eq!(transport.matches(".request(Method::GET, url)").count(), 1);
    assert_eq!(transport.matches(".request(method, url)").count(), 1);
    assert_eq!(transport.matches("fn change(").count(), 1);
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn an_unreadable_expiry_is_reported_once_without_its_value() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let server = MockServer::start().await;
    serve_owner(
        &server,
        "example-user",
        "User",
        ResponseTemplate::new(200).insert_header(
            "github-authentication-token-expiration",
            "next-week-EXPIRY-VALUE",
        ),
    )
    .await;
    serve(&server, "/user", ok(&json!({ "login": "example-user" }))).await;
    let client = client(&server);

    for _ in 0..2 {
        let identity = client.identify("example-user", &token()).await.unwrap();
        assert_eq!(identity.expires_at, None);
    }

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert_eq!(logs.matches("expiry").count(), 1, "{logs}");
    assert!(logs.contains("WARN"), "{logs}");
    assert!(!logs.contains("EXPIRY-VALUE"), "{logs}");
}

#[tokio::test]
async fn the_token_and_the_signed_address_never_reach_logs_or_errors() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    // Con `tracing-log` también recoge lo que las dependencias registran con `log`.
    let _guard = tracing_subscriber::util::SubscriberInitExt::set_default(subscriber);

    let server = MockServer::start().await;
    serve(
        &server,
        &log_route(),
        ResponseTemplate::new(302)
            .insert_header("location", "http://127.0.0.1:1/blob?sig=SIGNED-SENTINEL"),
    )
    .await;
    serve(
        &server,
        &format!("{BASE}/pulls"),
        refused(401, "Bad credentials"),
    )
    .await;
    let client = client(&server);

    let unreachable = client
        .step_log(&repo(), JobId(9), 2, &token())
        .await
        .unwrap_err();
    let rejected = client
        .open_pull_requests(&repo(), &token())
        .await
        .unwrap_err();
    tracing::info!("end of capture");

    assert_eq!(unreachable, NETWORK);
    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("end of capture"));
    // La captura incluye a las dependencias, así que la ausencia del centinela significa algo.
    assert!(logs.contains("hyper"), "{logs}");
    for text in [
        logs,
        format!("{unreachable:?} {unreachable} {rejected:?} {rejected}"),
    ] {
        assert!(!text.contains(SENTINEL), "token leaked");
        assert!(!text.contains("SIGNED-SENTINEL"), "signed address leaked");
    }
}

/// Valor centinela de un secreto filtrado: no puede salir de la respuesta falsa.
const LEAKED: &str = "leaked-secret-SENTINEL";

fn secret_body() -> Value {
    json!({
        "number": 4, "state": "open", "secret_type": "example_token",
        "secret_type_display_name": "Example token", "secret": LEAKED, "validity": "active",
        "publicly_leaked": true, "created_at": NOW, "provider": "Example", "multi_repo": true,
        "push_protection_bypassed": true, "push_protection_bypassed_at": NOW,
        "resolution_comment": LEAKED, "push_protection_bypass_request_comment": LEAKED,
        "html_url": "https://github.com/example-org/example.project/security/secret-scanning/4"
    })
}

fn pull_body(mergeable: &Value) -> Value {
    json!({
        "number": 3, "title": "Example \u{1b}[2J change", "user": { "login": "someone" },
        "state": "open", "draft": false, "merged": false, "body": "<img src=x>\n".repeat(3000),
        "additions": 5, "deletions": 2, "changed_files": 2,
        "head": { "ref": "feature", "sha": "abc" }, "base": { "ref": "main" },
        "mergeable": mergeable, "mergeable_state": "clean", "created_at": NOW,
        "html_url": "https://github.com/example-org/example.project/pull/3"
    })
}

#[tokio::test]
async fn a_secret_alert_never_asks_for_the_secret_nor_lets_it_out() {
    let server = MockServer::start().await;
    let route = format!("{BASE}/secret-scanning/alerts/4");
    serve(&server, &route, ok(&secret_body())).await;
    let locations = json!([
        { "type": "commit", "details": {
            "path": "config/example.env", "start_line": 2, "end_line": 2, "commit_sha": "abc",
            "blob_url": "https://api.github.test/blob", "secret": LEAKED,
            "html_url": "https://github.com/example-org/example.project/blob/abc/config/example.env"
        }},
        { "type": "issue_body", "details": { "html_url": "https://example.test/elsewhere" } }
    ]);
    serve(&server, &format!("{route}/locations"), ok(&locations)).await;

    let detail = client(&server)
        .secret_alert(&repo(), 4, &token())
        .await
        .unwrap();

    assert!(!format!("{detail:?}").contains(LEAKED));
    assert_eq!(detail.validity, Some(Validity::Active));
    assert_eq!(detail.provider.as_deref(), Some("Example"));
    assert_eq!(detail.multi_repo, Some(true));
    assert_eq!(detail.push_protection_bypassed, Some(true));
    assert!(detail.push_protection_bypassed_at.is_some());
    assert_eq!(detail.locations[0].kind, LocationKind::Commit);
    assert_eq!(
        detail.locations[0].path.as_deref(),
        Some("config/example.env")
    );
    assert_eq!(detail.locations[1].kind, LocationKind::Issue);
    // Un enlace que no es de GitHub no llega a la interfaz.
    assert_eq!(detail.locations[1].url, None);
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests {
        assert!(
            request
                .url
                .query_pairs()
                .any(|(key, value)| key == "hide_secret" && value == "true"),
            "{}",
            request.url
        );
    }
}

const BLOB: &str = "1111111111111111111111111111111111111111";
const COMMIT: &str = "2222222222222222222222222222222222222222";
/// El secreto dentro del archivo: corto y sin forma de credencial, para que solo lo tapen las columnas.
const IN_FILE: &str = "Sentinel-value";

fn location_json(kind: &str) -> Value {
    json!({ "type": kind, "details": {
        "path": "app/settings.py", "start_line": 2, "end_line": 2, "start_column": 8, "end_column": 22,
        "blob_sha": BLOB, "commit_sha": COMMIT
    }})
}

async fn serve_code(server: &MockServer, blob: ResponseTemplate) {
    let route = format!("{BASE}/secret-scanning/alerts/4/locations");
    let locations = json!([location_json("commit"), location_json("issue_body")]);
    let response = ok(&locations).insert_header("etag", "\"l\"");
    serve(server, &route, response).await;
    serve(server, &format!("{BASE}/git/blobs/{BLOB}"), blob).await;
    let commit = json!({
        "message": format!("add {IN_FILE}\n\nbody {IN_FILE}"),
        "author": { "name": "Example Person", "email": "person@example.test", "date": NOW },
        "committer": { "name": "Example Person", "date": NOW }
    });
    let response = ok(&commit).insert_header("etag", "\"c\"");
    serve(server, &format!("{BASE}/git/commits/{COMMIT}"), response).await;
}

fn file(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("etag", "\"b\"")
        .set_body_string(text)
}

#[tokio::test]
async fn the_code_of_a_secret_arrives_masked_and_the_file_is_never_cached() {
    let server = MockServer::start().await;
    let text = format!("# one\ngreet(\"{IN_FILE}\")\nthree\n");
    serve_code(&server, file(&text)).await;
    let github = client(&server);

    let mut cached = Vec::new();
    for _ in 0..2 {
        let code = github
            .secret_code(&repo(), 4, 0, 0, &token())
            .await
            .unwrap();
        cached.push(github.transport.cache_usage());

        assert!(!format!("{code:?}").contains(IN_FILE));
        let SecretCode::Shown(snippet) = code else {
            panic!("{code:?}");
        };
        let lines: Vec<&str> = snippet
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        assert_eq!(lines, ["# one", "greet(\"••••••••\")", "three"]);
        assert_eq!(snippet.title.as_deref(), Some("add ••••••••"));
        assert_eq!(snippet.author.as_deref(), Some("Example Person"));
        assert!(snippet.committed_at.is_some());
        assert_eq!(snippet.commit, COMMIT);
    }

    // Solo las ubicaciones: ni el archivo ni el commit, aunque traen `ETag`.
    assert_eq!(
        cached.iter().map(|usage| usage.0).collect::<Vec<_>>(),
        [1, 1]
    );
    let sent = requests(&server).await;
    let blobs: Vec<&Request> = sent
        .iter()
        .filter(|request| request.url.path().ends_with(BLOB))
        .collect();
    assert_eq!(blobs.len(), 2);
    for request in blobs {
        assert_eq!(request.headers["accept"], "application/vnd.github.raw+json");
        assert!(!request.headers.contains_key("if-none-match"));
    }
}

#[tokio::test]
async fn without_permission_or_file_the_reason_is_given_instead_of_code() {
    let huge = "a\n".repeat(300 * 1024);
    for (blob, reason) in [
        (
            refused(403, "Resource not accessible"),
            NoCode::NoPermission,
        ),
        (refused(404, "Not Found"), NoCode::Gone),
        (file(&huge), NoCode::TooLarge),
        (file("one line only"), NoCode::Mismatch),
    ] {
        let server = MockServer::start().await;
        serve_code(&server, blob).await;

        let code = client(&server)
            .secret_code(&repo(), 4, 0, 0, &token())
            .await
            .unwrap();

        assert_eq!(code, SecretCode::Withheld(reason));
    }
}

#[tokio::test]
async fn only_a_commit_location_has_code_and_errors_say_nothing_of_the_file() {
    let server = MockServer::start().await;
    serve_code(&server, refused(500, IN_FILE)).await;
    let github = client(&server);

    let issue = github.secret_code(&repo(), 4, 1, 0, &token()).await;
    assert_eq!(issue, Ok(SecretCode::Withheld(NoCode::NotACommit)));
    let missing = github.secret_code(&repo(), 4, 9, 0, &token()).await;
    assert_eq!(missing, Err(FetchError::Unavailable));
    assert_eq!(requests(&server).await.len(), 1);
    let broken = github.secret_code(&repo(), 4, 0, 0, &token()).await;
    assert_eq!(broken, Err(SERVER));
}

#[tokio::test]
async fn a_dependency_alert_brings_versions_score_and_plain_text() {
    let server = MockServer::start().await;
    let body = json!({
        "number": 9, "state": "open", "created_at": NOW,
        "html_url": "https://github.com/example-org/example.project/security/dependabot/9",
        "dependency": {
            "package": { "ecosystem": "cargo", "name": "example-crate" },
            "manifest_path": "Cargo.lock", "scope": "runtime", "relationship": "transitive"
        },
        "security_advisory": {
            "ghsa_id": "GHSA-0000-0000-0000", "cve_id": "CVE-2026-0000", "severity": "high",
            "summary": "Example", "description": "a\u{202e}b",
            "cvss_severities": {
                "cvss_v3": { "score": 7.5, "vector_string": "CVSS:3.1/AV:N" },
                "cvss_v4": { "score": 0.0, "vector_string": null }
            }
        },
        "security_vulnerability": {
            "severity": "high", "vulnerable_version_range": "< 1.2.0",
            "first_patched_version": { "identifier": "1.2.0" }
        }
    });
    serve(&server, &format!("{BASE}/dependabot/alerts/9"), ok(&body)).await;

    let detail = client(&server)
        .dependency_alert(&repo(), 9, &token())
        .await
        .unwrap();

    assert_eq!(detail.package, "example-crate");
    assert_eq!(detail.scope, Some(DependencyScope::Runtime));
    assert_eq!(detail.relationship, Some(Relationship::Transitive));
    assert_eq!(detail.vulnerable_range.as_deref(), Some("< 1.2.0"));
    assert_eq!(detail.patched_version.as_deref(), Some("1.2.0"));
    assert_eq!(detail.cvss_tenths, Some(75));
    assert!(!detail.description.contains('\u{202e}'));
}

#[tokio::test]
async fn a_fresh_detail_costs_nothing_unless_mergeability_is_unknown() {
    // Si se vuelve a leer el PR, también sus archivos: podrían ser de otro commit.
    for (mergeable, expected) in [(json!(true), 3), (Value::Null, 6)] {
        let server = MockServer::start().await;
        let route = format!("{BASE}/pulls/3");
        let cached = |body: &Value| ok(body).insert_header("etag", "\"example\"");
        serve(&server, &route, cached(&pull_body(&mergeable))).await;
        let files =
            json!([{ "filename": "a.rs", "status": "added", "additions": 5, "patch": "+x" }]);
        serve(&server, &format!("{route}/files"), cached(&files)).await;
        let client = client(&server);

        let first = client.pull_request(&repo(), 3, &token()).await.unwrap();
        client.pull_request(&repo(), 3, &token()).await.unwrap();

        assert_eq!(server.received_requests().await.unwrap().len(), expected);
        assert!(first.more_files);
        assert!(first.description_truncated);
        assert_eq!(first.description.chars().count(), MAX_DESCRIPTION);
        assert!(!first.title.contains('\u{1b}'));
        assert_eq!(first.files[0].status, FileStatus::Added);
    }
}

#[tokio::test]
async fn a_detail_that_is_gone_or_forbidden_says_which() {
    for (status, expected) in [
        (404, FetchError::Unavailable),
        (410, FetchError::Unavailable),
        (403, FetchError::NoPermission),
    ] {
        let server = MockServer::start().await;
        let route = format!("{BASE}/dependabot/alerts/1");
        let message = "Resource not accessible by personal access token";
        serve(&server, &route, refused(status, message)).await;

        let error = client(&server)
            .dependency_alert(&repo(), 1, &token())
            .await
            .unwrap_err();

        assert_eq!(error, expected, "{status}");
    }
}

#[tokio::test]
async fn the_latest_release_is_asked_without_a_token() {
    let server = MockServer::start().await;
    let route = "/repos/Hades0413/pluton-control/releases/latest";
    let body = json!({
        "tag_name": "v1.2.3", "published_at": NOW, "body": "Notes",
        "html_url": "https://github.com/Hades0413/pluton-control/releases/tag/v1.2.3"
    });
    serve(&server, route, ok(&body)).await;

    let release = client(&server).latest_release().await.unwrap().unwrap();

    assert_eq!(release.version, "1.2.3");
    assert_eq!(release.notes, "Notes");
    let requests = server.received_requests().await.unwrap();
    assert!(!requests[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn without_releases_or_with_a_draft_there_is_nothing_to_offer() {
    let route = "/repos/Hades0413/pluton-control/releases/latest";
    let draft = json!({
        "tag_name": "v1.2.3", "draft": true,
        "html_url": "https://github.com/Hades0413/pluton-control/releases/tag/v1.2.3"
    });
    for response in [ResponseTemplate::new(404), ok(&draft)] {
        let server = MockServer::start().await;
        serve(&server, route, response).await;

        assert_eq!(client(&server).latest_release().await, Ok(None));
    }
}

/// Lo que se descarga de la publicación `v9.0.0`.
const ASSET: &str = "/Hades0413/pluton-control/releases/download/v9.0.0/example.deb";

async fn redirects(server: &MockServer, from: &str, to: String) {
    Mock::given(method("GET"))
        .and(path(from))
        .respond_with(ResponseTemplate::new(302).insert_header("location", to.as_str()))
        .mount(server)
        .await;
}

async fn download(server: &MockServer, max: u64) -> (Result<(), FetchError>, Vec<u8>) {
    let mut received = Vec::new();
    let result = client(server)
        .download("9.0.0", "example.deb", max, |chunk| {
            received.extend_from_slice(chunk);
            true
        })
        .await;
    (result, received)
}

#[tokio::test]
async fn a_package_is_downloaded_from_the_release_through_allowed_hosts_and_without_a_token() {
    let server = MockServer::start().await;
    redirects(&server, ASSET, format!("{}/storage", server.uri())).await;
    Mock::given(method("GET"))
        .and(path("/storage"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"package".to_vec()))
        .mount(&server)
        .await;

    let (result, received) = download(&server, 7).await;

    assert_eq!(
        (result, received.as_slice()),
        (Ok(()), b"package".as_slice())
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|request| !request.headers.contains_key("authorization"))
    );
}

#[tokio::test]
async fn a_redirect_elsewhere_or_without_end_is_not_followed() {
    let server = MockServer::start().await;
    // El mismo servidor con otro nombre no está en la lista.
    let elsewhere = server.uri().replace("127.0.0.1", "localhost");
    redirects(&server, ASSET, format!("{elsewhere}/storage")).await;
    assert_eq!(download(&server, 100).await.0, Err(INVALID));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);

    let looping = MockServer::start().await;
    redirects(&looping, ASSET, format!("{}{ASSET}", looping.uri())).await;
    assert_eq!(download(&looping, 100).await.0, Err(INVALID));
    assert_eq!(looping.received_requests().await.unwrap().len(), 4);
}

#[tokio::test]
async fn a_package_bigger_than_expected_is_cut() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ASSET))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"package".to_vec()))
        .mount(&server)
        .await;

    let (result, received) = download(&server, 6).await;

    assert_eq!((result, received.len()), (Err(INVALID), 0));
}

#[tokio::test]
async fn the_package_of_a_release_needs_its_name_and_the_sums() {
    let server = MockServer::start().await;
    let digest = "A".repeat(64);
    let release = |assets: Value| json!({ "draft": false, "prerelease": false, "assets": assets });
    let deb = json!({ "name": "example.deb", "size": 7, "state": "uploaded",
                      "digest": format!("sha256:{digest}") });
    let sums = json!({ "name": "SHA256SUMS", "size": 90, "state": "uploaded", "digest": null });
    let route = "/repos/Hades0413/pluton-control/releases/tags/";
    for (tag, body) in [
        ("v1.0.0", release(json!([deb, sums]))),
        ("v2.0.0", release(json!([deb]))),
        (
            "v3.0.0",
            release(
                json!([{ "name": "example.deb", "size": 7, "state": "uploaded",
                             "digest": "md5:abc" }, sums]),
            ),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("{route}{tag}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }
    let client = client(&server);

    let found = client
        .package("1.0.0", "example.deb")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((found.size, found.digest), (7, Some(digest.to_lowercase())));
    assert_eq!(client.package("1.0.0", "other.deb").await, Ok(None));
    assert_eq!(client.package("2.0.0", "example.deb").await, Ok(None));
    // Un resumen que no se entiende no se ignora.
    assert_eq!(client.package("3.0.0", "example.deb").await, Err(INVALID));
    assert_eq!(client.package("4.0.0", "example.deb").await, Ok(None));
}

#[tokio::test]
async fn a_package_of_unknown_length_stops_at_the_limit() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0_u8; 4096];
        assert!(std::io::Read::read(&mut stream, &mut request).unwrap() > 0);
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n\
                  7\r\npackage\r\n0\r\n\r\n",
            )
            .unwrap();
    });
    let base: &'static str = Box::leak(format!("http://{address}").into_boxed_str());
    let client = GitHubClient::with(Config {
        web: base,
        insecure: true,
        ..Config::default()
    })
    .unwrap();

    let mut received = 0;
    let result = client
        .download("9.0.0", "example.deb", 6, |chunk| {
            received += chunk.len();
            true
        })
        .await;

    assert_eq!((result, received), (Err(INVALID), 0));
    serving.join().unwrap();
}

/// Un dato puede costar muchas peticiones: el tope va por petición y por token.
#[tokio::test(start_paused = true)]
async fn the_requests_of_a_token_never_pass_the_limit_of_a_minute() {
    let config = Config {
        base: "https://example.test",
        ..Config::default()
    };
    let transport = super::transport::Transport::new(config).unwrap();
    let session = transport.session(&token()).unwrap();
    let start = tokio::time::Instant::now();
    let mut sent = 0;
    while start.elapsed() < std::time::Duration::from_mins(1) {
        tokio::time::sleep(session.turn()).await;
        sent += 1;
    }
    assert!((700..=815).contains(&sent), "{sent}");
    let other = transport.anonymous();
    assert!(other.turn().is_zero());
}
