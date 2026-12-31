//! Cliente de la API REST de GitHub. La única forma de salir a la red es [`transport`]: lee con `GET` y solo escribe lo
//! que [`write`] sabe componer, la lista cerrada de `RemoteAction`.
//!
//! Los errores son las enumeraciones de la aplicación: ninguno lleva texto de GitHub, direcciones ni el token.
//!
//! El `runtime` de Tokio debe tener activados el reloj y la E/S.

mod advisories;
mod audit;
mod cache;
mod details;
mod device;
mod diff;
mod dto;
mod insight;
mod profile;
mod redact;
mod sources;
mod time;
mod transport;
mod workflow;
mod write;

// «Git local» tapa lo del disco con las mismas reglas que lo de GitHub.
#[cfg(unix)]
pub(crate) use diff::{Changed, diff as masked_patch, secret_file};
#[cfg(unix)]
pub(crate) use redact::whole as masked_file;
#[cfg(unix)]
pub(crate) use workflow::workflow as workflow_facts;

#[cfg(test)]
mod advisories_tests;
#[cfg(test)]
mod audit_tests;
#[cfg(all(test, unix))]
mod exclusions;
#[cfg(test)]
mod insight_tests;
#[cfg(all(test, unix))]
mod measure;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod write_tests;

use std::time::Duration;

/// El cliente HTTP no se pudo preparar (por ejemplo, sin certificados del sistema).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the HTTP client could not be created")]
pub struct ClientError;

const API: &str = "https://api.github.com";

/// Límites del cliente. Solo las pruebas cambian los valores.
#[derive(Debug, Clone)]
struct Config {
    base: &'static str,
    /// De donde se bajan los archivos de una publicación.
    web: &'static str,
    /// Los únicos servidores a los que puede redirigir una descarga.
    download_hosts: &'static [&'static str],
    /// Falso salvo en las pruebas, que usan un servidor local.
    insecure: bool,
    connect_timeout: Duration,
    /// Lo que se espera antes de repetir una petición que se quedó sin conexión.
    retry_wait: Duration,
    /// Hueco entre peticiones de un mismo token.
    gap: Duration,
    timeout: Duration,
    max_response: usize,
    /// Cuánto se conserva de un registro (su final).
    max_log: usize,
    /// Un registro más grande que esto no se descarga: queda «Ver en GitHub».
    max_log_download: usize,
    max_pages: usize,
    /// Cuánto se recuerda que una función está desactivada: esas respuestas no tienen `ETag` y sí consumen límite.
    unavailable_ttl: Duration,
    /// Lo mismo para «sin permiso»; más corto porque se puede arreglar sin cambiar de token.
    forbidden_ttl: Duration,
    cache_entries: usize,
    /// Memoria retenida (estimada) por las respuestas guardadas.
    cache_bytes: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base: API,
            web: "https://github.com",
            // Los que GitHub publica para las descargas de sus publicaciones (`/meta`, `domains`).
            download_hosts: &[
                "release-assets.githubusercontent.com",
                "objects.githubusercontent.com",
                "objects-origin.githubusercontent.com",
                "github-releases.githubusercontent.com",
            ],
            insecure: false,
            connect_timeout: Duration::from_secs(10),
            retry_wait: Duration::from_secs(1),
            gap: transport::GAP,
            timeout: Duration::from_secs(30),
            max_response: 10 * 1024 * 1024,
            max_log: 1024 * 1024,
            max_log_download: 64 * 1024 * 1024,
            max_pages: 50,
            unavailable_ttl: Duration::from_hours(1),
            forbidden_ttl: Duration::from_mins(15),
            // 200 repositorios con 20 estados de despliegue cada uno, y holgura.
            cache_entries: 8192,
            cache_bytes: 32 * 1024 * 1024,
        }
    }
}

pub use device::DeviceFlow;

/// Implementa todas las fuentes de GitHub. Se crea una vez y se reutiliza: guarda en memoria las respuestas con su
/// `ETag` y los límites de peticiones, separados por token.
pub struct GitHubClient {
    transport: transport::Transport,
    advisories: advisories::AdvisoryCache,
}

impl GitHubClient {
    /// Cliente contra `https://api.github.com`, solo por HTTPS.
    ///
    /// # Errors
    ///
    /// Si no se puede preparar TLS.
    pub fn new() -> Result<Self, ClientError> {
        Self::with(Config::default())
    }

    fn with(config: Config) -> Result<Self, ClientError> {
        Ok(Self {
            transport: transport::Transport::new(config)?,
            advisories: advisories::AdvisoryCache::default(),
        })
    }
}
