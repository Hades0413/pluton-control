//! Lo propio de una aplicación en marcha: arranque, errores de las órdenes y avisos en vivo.

use serde::Serialize;
use ts_rs::TS;

use crate::ci::RunDetailDto;

/// Código estable de un error. La interfaz lo traduce; nunca viaja texto del fallo, que podría llevar datos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ErrorCode")]
pub enum ErrorCodeDto {
    /// No se pudo abrir la caché.
    CacheUnavailable,
    /// La caché habría que recrearla y otro proceso la tiene abierta.
    CacheInUse,
    /// No se pudo preparar la aplicación (por ejemplo, TLS).
    StartupFailed,
    KeyringLocked,
    KeyringUnavailable,
    /// Falló una operación de la caché.
    Data,
    /// La configuración del usuario no se puede usar.
    Config,
    Network,
    RateLimited,
    Unauthorized,
    Forbidden,
    Server,
    InvalidResponse,
    /// GitHub no encuentra lo pedido.
    SourceUnavailable,
    NotFound,
    OwnerExcluded,
    MissingToken,
    InvalidOwner,
    InvalidToken,
    InvalidId,
    InvalidLink,
    OpenLinkFailed,
    /// El cambio de una preferencia no se ha podido guardar.
    ConfigNotSaved,
    AutostartFailed,
    /// Lo pedido lo cubre una entrada de todo el propietario en `labels.toml`.
    CoveredByOwner,
    /// Un secreto filtrado no se oculta sin fecha.
    SecretNeedsDate,
    /// No se ha podido guardar lo pospuesto.
    StateNotSaved,
    Internal,
}

/// El error de cualquier orden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "CommandError")]
pub struct CommandErrorDto {
    pub code: ErrorCodeDto,
}

impl From<ErrorCodeDto> for CommandErrorDto {
    fn from(code: ErrorCodeDto) -> Self {
        Self { code }
    }
}

/// Cómo arrancó la aplicación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AppStatus")]
pub struct AppStatusDto {
    /// Por qué no hay datos que mostrar; `null` si todo arrancó.
    pub startup_error: Option<ErrorCodeDto>,
    /// La caché no servía y se creó de nuevo: hay que volver a añadir las cuentas.
    pub cache_recreated: bool,
}

/// Una novedad de la ejecución que se mira.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename = "RunUpdate")]
pub enum RunUpdateDto {
    Detail {
        detail: Box<RunDetailDto>,
    },
    /// No hay ni datos en caché que enseñar.
    Failed {
        error: ErrorCodeDto,
        finished: bool,
    },
}
