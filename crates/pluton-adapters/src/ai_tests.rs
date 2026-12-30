use std::time::Duration;

use pluton_application::ports::{AiProvider, ProviderError};
use pluton_domain::ai::{AiMessage, AiPrompt, AiProviderKind, AiRole, AiStop, Endpoint};
use secrecy::SecretString;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{AiHttp, Timeouts};

/// Se construye: el repositorio no lleva cadenas con forma de clave.
fn key() -> SecretString {
    format!("sk-{}", "k".repeat(24)).into()
}

fn endpoint(provider: AiProviderKind, base: &str) -> Endpoint {
    Endpoint {
        provider,
        base: base.to_owned(),
        origin: base.to_owned(),
        host: "127.0.0.1".to_owned(),
        loopback: true,
    }
}

fn prompt() -> AiPrompt {
    AiPrompt {
        model: "example-model".to_owned(),
        system: "rules".to_owned(),
        messages: vec![AiMessage {
            role: AiRole::User,
            text: "question".to_owned(),
        }],
        max_output_tokens: 300,
    }
}

async fn answer(
    endpoint: &Endpoint,
    body: &str,
) -> (
    Result<pluton_application::ports::ProviderReply, ProviderError>,
    String,
) {
    let mut text = String::new();
    let reply = AiHttp::default()
        .stream(endpoint, Some(&key()), body, 4096, &mut |delta| {
            text.push_str(delta);
        })
        .await;
    (reply, text)
}

fn events(lines: &[&str]) -> ResponseTemplate {
    let body = format!("data: {}\n\n", lines.join("\n\ndata: "));
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

#[tokio::test]
async fn anthropic_sends_the_previewed_bytes_and_reads_the_stream() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("anthropic-version", "2026-10-21"))
        .respond_with(events(&[
            r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":2}}}"#,
            r#"{"type":"ping"}"#,
            r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"x"}}"#,
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel\u001b[31mlo"}}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":7}}"#,
            r#"{"type":"message_stop"}"#,
        ]))
        .mount(&server)
        .await;
    let endpoint = endpoint(AiProviderKind::Anthropic, &server.uri());
    let body = AiHttp::default().request_body(&endpoint, &prompt());

    let (reply, text) = answer(&endpoint, &body).await;

    let reply = reply.unwrap();
    assert_eq!(text, "Hello");
    assert_eq!(reply.stop, AiStop::Truncated);
    assert_eq!((reply.usage.input, reply.usage.output), (Some(12), Some(7)));
    let sent = &server.received_requests().await.unwrap()[0];
    assert_eq!(sent.body, body.as_bytes());
    assert_eq!(
        sent.headers["authorization"].to_str().unwrap(),
        format!("Bearer sk-{}", "k".repeat(24))
    );
    assert!(!body.contains("kkkk"));
    assert_eq!(
        body,
        r#"{"model":"example-model","max_tokens":300,"system":"rules","messages":[{"role":"user","content":"question"}],"stream":true}"#
    );
}

#[tokio::test]
async fn compatible_services_stream_and_report_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(events(&[
            r#"{"choices":[{"delta":{"role":"assistant"}}]}"#,
            r#"{"choices":[{"delta":{"content":"Hi"},"finish_reason":"stop"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":1}}"#,
            "[DONE]",
        ]))
        .mount(&server)
        .await;
    let endpoint = endpoint(
        AiProviderKind::OpenAiCompatible,
        &format!("{}/v1", server.uri()),
    );
    let body = AiHttp::default().request_body(&endpoint, &prompt());

    let (reply, text) = answer(&endpoint, &body).await;

    assert_eq!(text, "Hi");
    let reply = reply.unwrap();
    assert_eq!(reply.stop, AiStop::Complete);
    assert_eq!((reply.usage.input, reply.usage.output), (Some(5), Some(1)));
    assert!(body.contains(r#""max_tokens":300"#) && body.contains("include_usage"));
    let mut openai = endpoint.clone();
    openai.host = "api.openai.com".to_owned();
    let body = AiHttp::default().request_body(&openai, &prompt());
    assert!(body.contains(r#""max_completion_tokens":300"#) && !body.contains(r#""max_tokens""#));
}

#[tokio::test]
async fn every_refusal_has_its_own_error() {
    let cases = [
        (401, "{}", ProviderError::KeyRejected),
        (403, "{}", ProviderError::Forbidden),
        (
            403,
            r#"{"error":{"type":"permission_error"}}"#,
            ProviderError::Forbidden,
        ),
        (
            403,
            r#"{"error":{"code":"invalid_api_key"}}"#,
            ProviderError::KeyRejected,
        ),
        (402, "{}", ProviderError::Quota),
        (429, "{}", ProviderError::Quota),
        (404, "{}", ProviderError::ModelNotFound),
        (413, "{}", ProviderError::ContextTooLarge),
        (
            400,
            r#"{"error":{"code":"context_length_exceeded"}}"#,
            ProviderError::ContextTooLarge,
        ),
        (400, "not json", ProviderError::Rejected),
        (529, "{}", ProviderError::Server),
    ];
    for (status, body, expected) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&server)
            .await;
        let endpoint = endpoint(AiProviderKind::Anthropic, &server.uri());

        assert_eq!(answer(&endpoint, "{}").await.0, Err(expected), "{status}");
    }
}

#[tokio::test]
async fn a_redirect_is_not_followed_with_the_key() {
    let elsewhere = MockServer::start().await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(307).insert_header("location", elsewhere.uri().as_str()),
        )
        .mount(&server)
        .await;
    let endpoint = endpoint(AiProviderKind::Anthropic, &server.uri());

    let reply = answer(&endpoint, "{}").await.0;

    assert_eq!(reply, Err(ProviderError::InvalidResponse));
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_cut_stream_and_a_slow_server_are_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(events(&[
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"half"}}"#,
        ]))
        .mount(&server)
        .await;
    let endpoint = endpoint(AiProviderKind::Anthropic, &server.uri());
    let (reply, text) = answer(&endpoint, "{}").await;
    assert_eq!(
        (reply, text.as_str()),
        (Err(ProviderError::Network), "half")
    );

    server.reset().await;
    Mock::given(method("POST"))
        .respond_with(events(&[]).set_delay(Duration::from_secs(5)))
        .mount(&server)
        .await;
    let quick = AiHttp::new(Timeouts {
        total: Duration::from_millis(200),
        ..Timeouts::default()
    });
    let reply = quick.stream(&endpoint, None, "{}", 4096, &mut |_| {}).await;
    assert_eq!(reply, Err(ProviderError::Network));
}

#[tokio::test]
async fn lists_the_models_the_provider_still_offers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"data":[{"id":"model-a","display_name":"Model A","max_input_tokens":1000,"lifecycle":"active"},
                {"id":"model-old","lifecycle":"retired"},{"id":"model-b"}],"has_more":false}"#,
        ))
        .mount(&server)
        .await;
    let endpoint = endpoint(AiProviderKind::Anthropic, &server.uri());

    let models = AiHttp::default()
        .models(&endpoint, Some(&key()))
        .await
        .unwrap();

    let ids: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids, ["model-a", "model-b"]);
    assert_eq!(models[0].context_tokens, Some(1000));
}
