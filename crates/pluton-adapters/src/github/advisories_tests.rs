//! `GET /advisories` contra un servidor local, con paquetes inventados.

use pluton_application::ports::{AdvisorySource, FetchError};
use pluton_domain::alert::Severity;
use pluton_domain::git::lockfiles::{self, Format, Registries};
use pluton_domain::git::review::{Package, PackageEcosystem};
use pluton_domain::sync::SyncError;
use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::{Config, GitHubClient};

fn client(server: &MockServer) -> GitHubClient {
    let base: &'static str = Box::leak(server.uri().into_boxed_str());
    GitHubClient::with(Config {
        base,
        insecure: true,
        ..Config::default()
    })
    .unwrap()
}

fn package(ecosystem: PackageEcosystem, name: &str) -> Package {
    Package {
        ecosystem,
        name: name.to_owned(),
        version: "1.0.0".to_owned(),
    }
}

fn npm(count: usize) -> Vec<Package> {
    (0..count)
        .map(|n| package(PackageEcosystem::Npm, &format!("pkg-{n:04}")))
        .collect()
}

fn advisory(ghsa: &str, ecosystem: &str, name: &str) -> Value {
    json!({
        "ghsa_id": ghsa,
        "cve_id": "CVE-2099-0001",
        "html_url": format!("https://github.com/advisories/{ghsa}"),
        "summary": "Bad\u{1b}[31m thing",
        "severity": "high",
        "type": "reviewed",
        "withdrawn_at": null,
        "vulnerabilities": [
            { "package": { "ecosystem": ecosystem, "name": name },
              "vulnerable_version_range": "< 2.0.0", "first_patched_version": "2.0.0" },
            { "package": { "ecosystem": ecosystem, "name": "somebody-else" },
              "vulnerable_version_range": "< 9.0.0", "first_patched_version": null },
        ],
    })
}

async fn answering(response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/advisories"))
        .respond_with(response)
        .mount(&server)
        .await;
    server
}

async fn requests(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap()
}

fn affects(request: &Request) -> String {
    let found = request.url.query_pairs().find(|(key, _)| key == "affects");
    found.unwrap().1.into_owned()
}

#[tokio::test]
async fn asks_without_a_token_and_keeps_only_what_was_asked_for() {
    let mut withdrawn = advisory("GHSA-with-draw-n000", "pip", "My_Package");
    withdrawn["withdrawn_at"] = json!("2026-01-01T00:00:00Z");
    let mut unsafe_link = advisory("GHSA-link-0000-0000", "pip", "My_Package");
    unsafe_link["html_url"] = json!("https://evil.example.test/x");
    let server = answering(ResponseTemplate::new(200).set_body_json(json!([
        advisory("GHSA-aaaa-bbbb-cccc", "pip", "My_Package"),
        withdrawn,
        unsafe_link,
    ])))
    .await;

    let found = client(&server)
        .advisories(&[package(PackageEcosystem::Pip, "my-package")])
        .await
        .unwrap();

    assert_eq!((found.asked, found.complete), (1, true));
    assert_eq!(found.list.len(), 2);
    let first = &found.list[0];
    assert_eq!(first.summary, "Bad thing");
    assert_eq!(first.severity, Some(Severity::High));
    assert_eq!(first.affected.len(), 1);
    assert_eq!(first.affected[0].fixed.as_deref(), Some("2.0.0"));
    assert_eq!(
        found.list[1].url,
        "https://github.com/advisories/GHSA-link-0000-0000"
    );
    let sent = requests(&server).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method.as_str(), "GET");
    assert!(sent[0].headers.get("authorization").is_none());
    let asked = affects(&sent[0]);
    let mut asked: Vec<_> = asked.split(',').collect();
    asked.sort_unstable();
    assert_eq!(
        asked,
        [
            "My-Package@1.0.0",
            "My-package@1.0.0",
            "my-package@1.0.0",
            "my.package@1.0.0",
            "my_package@1.0.0",
        ]
    );
}

#[tokio::test]
async fn python_and_dotnet_names_are_asked_as_the_database_writes_them() {
    use PackageEcosystem::{Npm, Nuget, Pip, Rust};
    for (ecosystem, name, wanted) in [
        (Pip, "django", "Django"),
        (Pip, "pyyaml", "PyYAML"),
        (Pip, "python_jose", "python-jose"),
        (Pip, "Jinja2", "jinja2"),
        (Nuget, "newtonsoft.json", "Newtonsoft.Json"),
    ] {
        let server = answering(ResponseTemplate::new(200).set_body_json(json!([]))).await;
        let asked = [package(ecosystem, name)];
        client(&server).advisories(&asked).await.unwrap();
        let sent = affects(&requests(&server).await[0]);
        for each in [name, wanted] {
            let entry = format!("{each}@1.0.0");
            assert!(sent.split(',').any(|found| found == entry), "{sent}");
        }
    }
    for ecosystem in [Npm, Rust] {
        let server = answering(ResponseTemplate::new(200).set_body_json(json!([]))).await;
        let asked = [package(ecosystem, "Some_name")];
        client(&server).advisories(&asked).await.unwrap();
        assert_eq!(affects(&requests(&server).await[0]), "Some_name@1.0.0");
    }
}

#[tokio::test]
async fn npm_is_also_asked_for_malware_and_answers_are_remembered() {
    let server = MockServer::start().await;
    let mut malware = advisory("GHSA-mmmm-mmmm-mmmm", "npm", "pkg-0000");
    malware["type"] = json!("malware");
    Mock::given(query_param("type", "malware"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([malware])))
        .mount(&server)
        .await;
    Mock::given(query_param_is_missing("type"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(&server)
        .await;
    let client = client(&server);

    let first = client.advisories(&npm(1)).await.unwrap();
    let second = client.advisories(&npm(1)).await.unwrap();

    assert!(first.list[0].malware);
    assert_eq!(first, second);
    assert_eq!(requests(&server).await.len(), 2);
}

#[tokio::test]
async fn long_lists_are_split_and_pages_followed_within_the_budget() {
    let server = MockServer::start().await;
    let next = format!(
        "<{}/advisories?after=x&affects=z>; rel=\"next\"",
        server.uri()
    );
    Mock::given(query_param("after", "x"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(query_param_is_missing("after"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!([]))
                .insert_header("link", next.as_str()),
        )
        .mount(&server)
        .await;
    let long: Vec<Package> = (0..150)
        .map(|n| {
            package(
                PackageEcosystem::Npm,
                &format!("@scope/{}-{n:04}", "n".repeat(80)),
            )
        })
        .collect();

    let found = client(&server).advisories(&long).await.unwrap();

    assert_eq!((found.asked, found.complete), (150, true));
    let sent = requests(&server).await;
    for request in sent
        .iter()
        .filter(|r| r.url.query_pairs().all(|(k, _)| k != "after"))
    {
        assert!(request.url.as_str().len() <= 6000);
        assert!(affects(request).split(',').count() <= 250);
    }

    // Con 40 peticiones como mucho, lo que no quepa se dice.
    let server = answering(ResponseTemplate::new(200).set_body_json(json!([]))).await;
    let found = GitHubClient::advisories(&client(&server), &npm(6000))
        .await
        .unwrap();
    assert_eq!(requests(&server).await.len(), 40);
    assert_eq!((found.asked, found.complete), (5000, false));
}

#[tokio::test]
async fn a_rate_limit_keeps_what_was_already_answered() {
    let limited = ResponseTemplate::new(403)
        .insert_header("x-ratelimit-remaining", "0")
        .set_body_json(json!({ "message": "API rate limit exceeded" }));
    let server = answering(limited.clone()).await;
    let error = client(&server).advisories(&npm(1)).await.unwrap_err();
    assert_eq!(error, FetchError::Failed(SyncError::RateLimited));

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([advisory(
            "GHSA-aaaa-bbbb-cccc",
            "npm",
            "pkg-0000"
        )])))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(limited)
        .mount(&server)
        .await;

    let found = client(&server).advisories(&npm(600)).await.unwrap();

    assert_eq!((found.asked, found.complete), (250, false));
    assert_eq!(found.list.len(), 1);
    assert_eq!(requests(&server).await.len(), 3);
}

#[tokio::test]
async fn a_private_package_never_reaches_the_address() {
    let lock = r#"{"lockfileVersion":3,"packages":{
        "node_modules/public-one":{"version":"1.0.0","resolved":"https://registry.npmjs.org/a.tgz"},
        "node_modules/hidden-one":{"version":"1.0.0","resolved":"https://npm.example.test/h.tgz"},
        "node_modules/@hidden/two":{"version":"1.0.0"},
        "node_modules/hidden-git":{"version":"1.0.0","resolved":"git+ssh://git@example.test/x.git"}}}"#;
    let mut registries = Registries::default();
    registries.npmrc("@hidden:registry=https://npm.example.test/");
    let read = lockfiles::read(Format::Npm, lock.as_bytes(), &registries).unwrap();
    let packages: Vec<Package> = read.packages.into_iter().collect();
    let server = answering(ResponseTemplate::new(200).set_body_json(json!([]))).await;

    client(&server).advisories(&packages).await.unwrap();

    let sent = requests(&server).await;
    assert!(!sent.is_empty());
    for request in sent {
        assert_eq!(affects(&request), "public-one@1.0.0");
        assert!(!request.url.as_str().contains("hidden"), "{}", request.url);
    }
}
