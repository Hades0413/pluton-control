//! El *device flow* de una GitHub App: las dos únicas peticiones `POST` de la aplicación hacia GitHub.
//!
//! Van a `github.com`, nunca a la API, solo a las dos rutas del flujo, sin seguir redirecciones, sin secreto de cliente
//! y sin registrar lo enviado ni lo recibido.

use std::time::Duration;

use pluton_application::{AppTokens, AuthError, DeviceAuthorizer, DeviceCode, Poll};
use pluton_domain::link::GitHubUrl;
use pluton_domain::preferences::is_app_identifier;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;

const BASE: &str = "https://github.com";
const CODE_PATH: &str = "/login/device/code";
const TOKEN_PATH: &str = "/login/oauth/access_token";
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_BODY: usize = 64 * 1024;

#[derive(Debug, Default)]
pub struct DeviceFlow {
    /// Solo las pruebas apuntan a un servidor local.
    base: Option<String>,
    /// Se crea al primer uso: sin «Conectar con GitHub» no existe.
    client: std::sync::OnceLock<Option<Client>>,
}

#[derive(Deserialize)]
struct CodeAnswer {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Option<String>,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
    refresh_token_expires_in: Option<u64>,
    error: Option<String>,
    interval: Option<u64>,
}

/// Un token sin espacios ni saltos, que es lo que se puede guardar.
fn token(text: String) -> Result<SecretString, AuthError> {
    if text.is_empty() || text.len() > 512 || !text.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(AuthError::InvalidResponse);
    }
    Ok(SecretString::from(text))
}

fn failure(error: &str) -> AuthError {
    match error {
        "incorrect_client_credentials" | "device_flow_disabled" => AuthError::Rejected,
        "bad_refresh_token" | "unauthorized_client" => AuthError::Revoked,
        _ => AuthError::InvalidResponse,
    }
}

impl TokenAnswer {
    fn tokens(self) -> Result<AppTokens, AuthError> {
        Ok(AppTokens {
            access: token(self.access_token.ok_or(AuthError::InvalidResponse)?)?,
            access_expires_in: self.expires_in.map(Duration::from_secs),
            refresh: self.refresh_token.map(token).transpose()?,
            refresh_expires_in: self.refresh_token_expires_in.map(Duration::from_secs),
        })
    }
}

impl DeviceFlow {
    #[cfg(test)]
    pub(crate) fn at(base: String) -> Self {
        Self {
            base: Some(base),
            ..Self::default()
        }
    }

    fn client(&self) -> Result<&Client, AuthError> {
        self.client
            .get_or_init(|| {
                let builder = Client::builder()
                    .user_agent("pluton-control")
                    .redirect(Policy::none())
                    .referer(false)
                    .timeout(TIMEOUT);
                if self.base.is_some() {
                    builder.no_proxy()
                } else {
                    builder.https_only(true)
                }
                .build()
                .ok()
            })
            .as_ref()
            .ok_or(AuthError::Network)
    }

    async fn post<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        fields: &[(&str, &str)],
    ) -> Result<T, AuthError> {
        let base = self.base.as_deref().unwrap_or(BASE);
        let url = format!("{base}{path}");
        // La codificación de formulario, con la que ya trae `Url`.
        let mut form = Url::parse(BASE).map_err(|_| AuthError::InvalidResponse)?;
        form.query_pairs_mut().extend_pairs(fields);
        let mut response = self
            .client()?
            .post(url)
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_owned())
            .send()
            .await
            .map_err(|_| AuthError::Network)?;
        let status = response.status().as_u16();
        let mut body = zeroize::Zeroizing::new(Vec::new());
        while let Some(chunk) = response.chunk().await.map_err(|_| AuthError::Network)? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(AuthError::InvalidResponse);
            }
            body.extend_from_slice(&chunk);
        }
        match status {
            // Al pedir el código, la aplicación no existe; con ella ya autorizada, es un fallo pasajero.
            404 if path == CODE_PATH => Err(AuthError::Rejected),
            404 | 429 | 500..=599 => Err(AuthError::Network),
            _ => serde_json::from_slice(&body).map_err(|_| AuthError::InvalidResponse),
        }
    }
}

fn client_id(client_id: &str) -> Result<&str, AuthError> {
    Some(client_id)
        .filter(|id| is_app_identifier(id))
        .ok_or(AuthError::Rejected)
}

impl DeviceAuthorizer for DeviceFlow {
    async fn start(&self, id: &str) -> Result<DeviceCode, AuthError> {
        let fields = [("client_id", client_id(id)?)];
        let answer: CodeAnswer = self.post(CODE_PATH, &fields).await?;
        if let Some(error) = &answer.error {
            return Err(failure(error));
        }
        let invalid = AuthError::InvalidResponse;
        let user_code = answer
            .user_code
            .filter(|code| {
                code.len() <= 20
                    && code
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
            .ok_or(invalid)?;
        Ok(DeviceCode {
            device_code: token(answer.device_code.ok_or(invalid)?)?,
            user_code,
            verification_uri: answer
                .verification_uri
                .as_deref()
                .and_then(|url| GitHubUrl::parse(url).ok())
                .ok_or(invalid)?,
            expires_in: Duration::from_secs(answer.expires_in.ok_or(invalid)?.min(3_600)),
            interval: Duration::from_secs(answer.interval.unwrap_or(5).min(120)),
        })
    }

    async fn poll(&self, id: &str, device_code: &SecretString) -> Result<Poll, AuthError> {
        let fields = [
            ("client_id", client_id(id)?),
            ("device_code", device_code.expose_secret()),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        let answer: TokenAnswer = self.post(TOKEN_PATH, &fields).await?;
        Ok(match answer.error.as_deref() {
            None => Poll::Granted(answer.tokens()?),
            Some("authorization_pending") => Poll::Pending,
            Some("slow_down") => Poll::SlowDown(
                answer
                    .interval
                    .map(|seconds| Duration::from_secs(seconds.min(300))),
            ),
            Some("expired_token") => Poll::Expired,
            Some("access_denied") => Poll::Denied,
            Some(other) => return Err(failure(other)),
        })
    }

    async fn refresh(
        &self,
        id: &str,
        refresh_token: &SecretString,
    ) -> Result<AppTokens, AuthError> {
        let fields = [
            ("client_id", client_id(id)?),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.expose_secret()),
        ];
        let answer: TokenAnswer = self.post(TOKEN_PATH, &fields).await?;
        if let Some(error) = &answer.error {
            tracing::warn!("the GitHub session could not be renewed");
            return Err(failure(error));
        }
        answer.tokens()
    }
}

#[cfg(test)]
#[path = "device_tests.rs"]
mod tests;
