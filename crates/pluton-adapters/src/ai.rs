//! El proveedor de IA elegido por la persona: Anthropic o cualquiera con la interfaz de `OpenAI`.
//!
//! No sigue redirecciones (la clave no puede acabar en otro servidor), sin TLS solo habla con este equipo, todo tiene
//! tiempo y tamaño máximos y nada de lo enviado, lo recibido ni la clave se registra o viaja en un error.

use std::time::Duration;

use pluton_application::ports::{AiProvider, ProviderError, ProviderReply};
use pluton_domain::ai::{
    AiModel, AiPrompt, AiProviderKind, AiRole, AiStop, AiUsage, Endpoint, tokens_of,
};
use pluton_domain::log::sanitize;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Client, RequestBuilder, Response};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// La última versión de la interfaz de Anthropic; sin ella la petición se rechaza.
const ANTHROPIC_VERSION: &str = "2026-10-21";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MODELS_TIMEOUT: Duration = Duration::from_secs(30);
/// Sin recibir nada durante este tiempo se corta: un modelo que razona puede callar un rato.
const IDLE_TIMEOUT: Duration = Duration::from_mins(2);
const TOTAL_TIMEOUT: Duration = Duration::from_mins(10);
const MAX_STREAM: usize = 16 * 1024 * 1024;
const MAX_LINE: usize = 256 * 1024;
const MAX_JSON: usize = 4 * 1024 * 1024;
const MAX_MODELS: usize = 2_000;
/// Margen sobre el máximo de salida antes de cortar: la estimación por bytes va a lo alto.
const LOCAL_CUT: u64 = 4;

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub connect: Duration,
    pub idle: Duration,
    pub total: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: CONNECT_TIMEOUT,
            idle: IDLE_TIMEOUT,
            total: TOTAL_TIMEOUT,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AiHttp {
    timeouts: Timeouts,
    /// Se crean al primer uso: con el asistente apagado no existe ningún cliente.
    remote: std::sync::OnceLock<Option<Client>>,
    local: std::sync::OnceLock<Option<Client>>,
}

#[derive(Serialize)]
struct Turn<'a> {
    role: &'static str,
    content: &'a str,
}

#[derive(Serialize)]
struct AnthropicBody<'a> {
    model: &'a str,
    max_tokens: u32,
    system: &'a str,
    messages: Vec<Turn<'a>>,
    stream: bool,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

#[derive(Serialize)]
struct OpenAiBody<'a> {
    model: &'a str,
    messages: Vec<Turn<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_completion_tokens: Option<u32>,
    stream: bool,
    stream_options: StreamOptions,
}

fn turns(prompt: &AiPrompt) -> impl Iterator<Item = Turn<'_>> {
    prompt.messages.iter().map(|message| Turn {
        role: match message.role {
            AiRole::User => "user",
            AiRole::Assistant => "assistant",
        },
        content: &message.text,
    })
}

#[derive(Deserialize, Default)]
struct Failure {
    #[serde(default)]
    error: FailureBody,
}

#[derive(Deserialize, Default)]
struct FailureBody {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    code: Option<serde_json::Value>,
}

impl FailureBody {
    fn is(&self, name: &str) -> bool {
        self.kind.as_deref() == Some(name)
            || self.code.as_ref().and_then(serde_json::Value::as_str) == Some(name)
    }

    /// Por el código, nunca por el texto del mensaje.
    fn error(&self) -> Option<ProviderError> {
        [
            ("context_length_exceeded", ProviderError::ContextTooLarge),
            ("request_too_large", ProviderError::ContextTooLarge),
            ("model_not_found", ProviderError::ModelNotFound),
            ("insufficient_quota", ProviderError::Quota),
            ("rate_limit_error", ProviderError::Quota),
            ("billing_error", ProviderError::Quota),
            ("authentication_error", ProviderError::KeyRejected),
            ("invalid_api_key", ProviderError::KeyRejected),
            ("permission_error", ProviderError::Forbidden),
            ("overloaded_error", ProviderError::Server),
            ("api_error", ProviderError::Server),
        ]
        .into_iter()
        .find(|(name, _)| self.is(name))
        .map(|(_, error)| error)
    }
}

async fn refusal(mut response: Response) -> ProviderError {
    let status = response.status().as_u16();
    let mut body = Vec::new();
    while body.len() < 16 * 1024 {
        match response.chunk().await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            _ => break,
        }
    }
    let failure: Failure = serde_json::from_slice(&body).unwrap_or_default();
    match status {
        401 => ProviderError::KeyRejected,
        // Un 403 no siempre es la clave: manda el código.
        403 => failure.error.error().unwrap_or(ProviderError::Forbidden),
        402 | 429 => ProviderError::Quota,
        404 => ProviderError::ModelNotFound,
        413 => ProviderError::ContextTooLarge,
        500..=599 => ProviderError::Server,
        400..=499 => failure.error.error().unwrap_or(ProviderError::Rejected),
        // También las redirecciones, que no se siguen.
        _ => ProviderError::InvalidResponse,
    }
}

fn unreachable(error: &reqwest::Error) -> ProviderError {
    if error.is_connect() || error.is_builder() {
        ProviderError::Unreachable
    } else {
        ProviderError::Network
    }
}

/// Lo que se va sabiendo de la respuesta.
#[derive(Default)]
struct Progress {
    stop: Option<AiStop>,
    usage: AiUsage,
    done: bool,
    /// Bytes de todo lo generado, también el razonamiento. Se convierten a tokens una sola vez: redondear cada
    /// fragmento contaría el triple.
    bytes: usize,
}

impl Progress {
    fn generated(&mut self, fragment: &str) {
        self.bytes = self.bytes.saturating_add(fragment.len());
    }

    fn tokens(&self) -> u64 {
        tokens_of(self.bytes)
    }
}

#[derive(Deserialize)]
struct AnthropicEvent {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    message: Option<AnthropicMessage>,
    #[serde(default)]
    delta: Option<AnthropicDelta>,
    #[serde(default)]
    usage: Option<AnthropicUsage>,
    #[serde(default)]
    error: Option<FailureBody>,
}

#[derive(Deserialize)]
struct AnthropicMessage {
    usage: Option<AnthropicUsage>,
}

#[derive(Deserialize)]
struct AnthropicDelta {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    thinking: Option<String>,
    #[serde(default)]
    partial_json: Option<String>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct AnthropicUsage {
    #[serde(default, rename = "input_tokens")]
    input: Option<u64>,
    #[serde(default, rename = "cache_creation_input_tokens")]
    cache_write: Option<u64>,
    #[serde(default, rename = "cache_read_input_tokens")]
    cache_read: Option<u64>,
    #[serde(default, rename = "output_tokens")]
    output: Option<u64>,
}

impl AnthropicUsage {
    fn add_to(&self, usage: &mut AiUsage) {
        if let Some(input) = self.input {
            let cached = self
                .cache_write
                .unwrap_or(0)
                .saturating_add(self.cache_read.unwrap_or(0));
            usage.input = Some(input.saturating_add(cached));
        }
        // Acumulado: sustituye.
        usage.output = self.output.or(usage.output);
    }
}

fn anthropic_event(
    data: &str,
    progress: &mut Progress,
    sink: &mut (dyn FnMut(&str) + Send),
) -> Result<(), ProviderError> {
    let event: AnthropicEvent =
        serde_json::from_str(data).map_err(|_| ProviderError::InvalidResponse)?;
    match event.kind.as_str() {
        "message_start" => {
            if let Some(usage) = event.message.and_then(|message| message.usage) {
                usage.add_to(&mut progress.usage);
                // La salida de este evento es provisional: la final llega en `message_delta`.
                progress.usage.output = None;
            }
        }
        "content_block_delta" => {
            // El razonamiento y lo que no sea texto no se enseñan.
            if let Some(delta) = event.delta {
                for hidden in [&delta.thinking, &delta.partial_json].into_iter().flatten() {
                    progress.generated(hidden);
                }
                if delta.kind.as_deref() == Some("text_delta")
                    && let Some(text) = delta.text
                {
                    progress.generated(&text);
                    sink(&sanitize(&text));
                }
            }
        }
        "message_delta" => {
            if let Some(usage) = event.usage {
                usage.add_to(&mut progress.usage);
            }
            progress.stop = event
                .delta
                .and_then(|delta| delta.stop_reason)
                .map(|reason| match reason.as_str() {
                    "max_tokens" => AiStop::Truncated,
                    "refusal" => AiStop::Refused,
                    _ => AiStop::Complete,
                })
                .or(progress.stop);
        }
        "message_stop" => progress.done = true,
        "error" => {
            return Err(event
                .error
                .and_then(|error| error.error())
                .unwrap_or(ProviderError::Server));
        }
        _ => {}
    }
    Ok(())
}

#[derive(Deserialize)]
struct OpenAiChunk {
    #[serde(default)]
    choices: Vec<OpenAiChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
    #[serde(default)]
    error: Option<FailureBody>,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    #[serde(default)]
    delta: Option<OpenAiDelta>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiDelta {
    #[serde(default)]
    content: Option<String>,
    /// Los compatibles que razonan lo mandan en uno de estos.
    #[serde(default)]
    reasoning: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiUsage {
    #[serde(default)]
    prompt_tokens: Option<u64>,
    #[serde(default)]
    completion_tokens: Option<u64>,
}

fn openai_event(
    data: &str,
    progress: &mut Progress,
    sink: &mut (dyn FnMut(&str) + Send),
) -> Result<(), ProviderError> {
    if data == "[DONE]" {
        progress.done = true;
        return Ok(());
    }
    let chunk: OpenAiChunk =
        serde_json::from_str(data).map_err(|_| ProviderError::InvalidResponse)?;
    if let Some(error) = chunk.error {
        return Err(error.error().unwrap_or(ProviderError::Server));
    }
    if let Some(usage) = chunk.usage {
        progress.usage = AiUsage {
            input: usage.prompt_tokens,
            output: usage.completion_tokens,
        };
    }
    for choice in chunk.choices.into_iter().take(1) {
        if let Some(delta) = choice.delta {
            for hidden in [&delta.reasoning, &delta.reasoning_content]
                .into_iter()
                .flatten()
            {
                progress.generated(hidden);
            }
            if let Some(text) = delta.content {
                progress.generated(&text);
                sink(&sanitize(&text));
            }
        }
        if let Some(reason) = choice.finish_reason {
            progress.stop = Some(match reason.as_str() {
                "length" => AiStop::Truncated,
                "content_filter" => AiStop::Refused,
                _ => AiStop::Complete,
            });
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<ModelEntry>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    last_id: Option<String>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    max_input_tokens: Option<u64>,
    #[serde(default)]
    lifecycle: Option<String>,
}

impl AiHttp {
    #[must_use]
    pub fn new(timeouts: Timeouts) -> Self {
        Self {
            timeouts,
            ..Self::default()
        }
    }

    fn client(&self, endpoint: &Endpoint) -> Result<&Client, ProviderError> {
        let local = endpoint.loopback;
        let cell = if local { &self.local } else { &self.remote };
        cell.get_or_init(|| {
            let builder = Client::builder()
                .user_agent("pluton-control")
                .redirect(Policy::none())
                .referer(false)
                .connect_timeout(self.timeouts.connect)
                .read_timeout(self.timeouts.idle);
            // Hacia este equipo, sin intermediarios: un proxy del entorno recibiría la clave.
            if local {
                builder.no_proxy()
            } else {
                builder.https_only(true)
            }
            .build()
            .ok()
        })
        .as_ref()
        .ok_or(ProviderError::Unreachable)
    }

    fn authorized(
        request: RequestBuilder,
        endpoint: &Endpoint,
        key: Option<&SecretString>,
    ) -> Result<RequestBuilder, ProviderError> {
        let mut request = request;
        if endpoint.provider == AiProviderKind::Anthropic {
            request = request.header("anthropic-version", ANTHROPIC_VERSION);
        }
        if let Some(key) = key {
            let text = Zeroizing::new(format!("Bearer {}", key.expose_secret()));
            let mut value = HeaderValue::from_str(&text).map_err(|_| ProviderError::KeyRejected)?;
            value.set_sensitive(true);
            request = request.header(AUTHORIZATION, value);
        }
        Ok(request)
    }

    async fn page(
        &self,
        endpoint: &Endpoint,
        key: Option<&SecretString>,
        url: &str,
    ) -> Result<ModelList, ProviderError> {
        let request = self
            .client(endpoint)?
            .get(url)
            .timeout(MODELS_TIMEOUT)
            .header(ACCEPT, "application/json");
        let mut response = Self::authorized(request, endpoint, key)?
            .send()
            .await
            .map_err(|error| unreachable(&error))?;
        if !response.status().is_success() {
            return Err(refusal(response).await);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ProviderError::Network)? {
            if body.len() + chunk.len() > MAX_JSON {
                return Err(ProviderError::InvalidResponse);
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| ProviderError::InvalidResponse)
    }
}

impl AiProvider for AiHttp {
    fn request_body(&self, endpoint: &Endpoint, prompt: &AiPrompt) -> String {
        let body = match endpoint.provider {
            AiProviderKind::Anthropic => serde_json::to_string(&AnthropicBody {
                model: &prompt.model,
                max_tokens: prompt.max_output_tokens,
                system: &prompt.system,
                messages: turns(prompt).collect(),
                stream: true,
            }),
            AiProviderKind::OpenAiCompatible => {
                // `OpenAI` retiró `max_tokens`; los compatibles siguen documentando ese.
                let openai = endpoint.host == "api.openai.com";
                let system = Turn {
                    role: "system",
                    content: &prompt.system,
                };
                serde_json::to_string(&OpenAiBody {
                    model: &prompt.model,
                    messages: std::iter::once(system).chain(turns(prompt)).collect(),
                    max_tokens: (!openai).then_some(prompt.max_output_tokens),
                    max_completion_tokens: openai.then_some(prompt.max_output_tokens),
                    stream: true,
                    stream_options: StreamOptions {
                        include_usage: true,
                    },
                })
            }
        };
        // Solo textos y números: no puede fallar.
        body.unwrap_or_default()
    }

    async fn stream(
        &self,
        endpoint: &Endpoint,
        key: Option<&SecretString>,
        body: &str,
        max_output_tokens: u32,
        sink: &mut (dyn FnMut(&str) + Send),
    ) -> Result<ProviderReply, ProviderError> {
        let anthropic = endpoint.provider == AiProviderKind::Anthropic;
        let path = if anthropic {
            "/v1/messages"
        } else {
            "/chat/completions"
        };
        let request = self
            .client(endpoint)?
            .post(format!("{}{path}", endpoint.base))
            .timeout(self.timeouts.total)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "text/event-stream")
            .body(body.to_owned());
        let mut response = Self::authorized(request, endpoint, key)?
            .send()
            .await
            .map_err(|error| unreachable(&error))?;
        if !response.status().is_success() {
            return Err(refusal(response).await);
        }

        let mut progress = Progress::default();
        let mut pending = Vec::new();
        let mut received = 0;
        while !progress.done {
            let Some(chunk) = response.chunk().await.map_err(|_| ProviderError::Network)? else {
                break;
            };
            received += chunk.len();
            pending.extend_from_slice(&chunk);
            let mut start = 0;
            while let Some(end) = pending[start..].iter().position(|&byte| byte == b'\n') {
                let line = String::from_utf8_lossy(&pending[start..start + end]);
                start += end + 1;
                let Some(data) = line.trim_end_matches('\r').strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if anthropic {
                    anthropic_event(data, &mut progress, sink)?;
                } else {
                    openai_event(data, &mut progress, sink)?;
                }
                // Quien no respeta el máximo se corta aquí, sin esperar a que termine.
                if progress.tokens() > u64::from(max_output_tokens) * LOCAL_CUT {
                    return Ok(ProviderReply {
                        stop: AiStop::Truncated,
                        // Sin uso final: cuenta lo apartado o lo generado.
                        usage: AiUsage::default(),
                        generated: progress.tokens(),
                    });
                }
            }
            pending.drain(..start);
            if received > MAX_STREAM || pending.len() > MAX_LINE {
                return Err(ProviderError::InvalidResponse);
            }
        }
        // Un flujo que se corta sin decir que ha terminado no es una respuesta completa.
        let stop = progress
            .stop
            .or(progress.done.then_some(AiStop::Complete))
            .ok_or(ProviderError::Network)?;
        Ok(ProviderReply {
            stop,
            usage: progress.usage,
            generated: progress.tokens(),
        })
    }

    async fn models(
        &self,
        endpoint: &Endpoint,
        key: Option<&SecretString>,
    ) -> Result<Vec<AiModel>, ProviderError> {
        let anthropic = endpoint.provider == AiProviderKind::Anthropic;
        let first = if anthropic {
            format!("{}/v1/models?limit=1000", endpoint.base)
        } else {
            format!("{}/models", endpoint.base)
        };
        let mut url = first.clone();
        let mut models = Vec::new();
        for _ in 0..5 {
            let list = self.page(endpoint, key, &url).await?;
            models.extend(
                list.data
                    .into_iter()
                    .filter(|model| {
                        !matches!(model.lifecycle.as_deref(), Some("deprecated" | "retired"))
                    })
                    .filter(|model| pluton_domain::ai::is_model_name(&model.id))
                    .map(|model| AiModel {
                        name: sanitize(model.display_name.as_deref().unwrap_or(&model.id)),
                        context_tokens: model.max_input_tokens,
                        id: model.id,
                    }),
            );
            let next = list
                .last_id
                .filter(|id| anthropic && list.has_more && pluton_domain::ai::is_model_name(id));
            match next {
                Some(after) if models.len() < MAX_MODELS => {
                    url = format!("{first}&after_id={after}");
                }
                _ => break,
            }
        }
        models.truncate(MAX_MODELS);
        Ok(models)
    }
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
