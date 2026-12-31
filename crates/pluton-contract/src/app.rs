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
    /// El enlace lleva a un propietario o repositorio excluido.
    LinkExcluded,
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
    /// Esta instalación no se actualiza desde la aplicación.
    UpdateUnsupported,
    /// No hay un paquete más nuevo que descargar.
    UpdateUnavailable,
    /// Lo descargado no coincide con su suma.
    UpdateUnverified,
    UpdateNotSaved,
    /// La persona ha cancelado.
    Cancelled,
    /// Falta el nombre o la fecha, o algo es demasiado largo.
    EntryInvalid,
    /// Lo escrito parece una clave: no se guarda.
    EntryCredential,
    /// Ya no caben más caducidades.
    EntryFull,
    /// La ruta del calendario no vale.
    ExportPath,
    ExportFailed,
    /// Falta algo en la acción, o es demasiado larga.
    RemoteInvalid,
    /// Lo escrito lleva una credencial y se iba a publicar.
    RemoteCredential,
    /// El token o la cuenta no dejan hacerlo.
    RemoteForbidden,
    /// Conflictos, comprobaciones sin pasar, aprobaciones que faltan…
    RemoteNotReady,
    /// Hay otra acción enviándose.
    RemoteBusy,
    /// Es de trabajo o de cliente y no se ha activado actuar en ellos.
    RemoteLabelLocked,
    /// La rama ha cambiado desde que se miró.
    RemoteHeadMoved,
    /// Sin poder apuntarla, no se hace.
    RemoteNotRecorded,
    /// Se envió y no se sabe si se hizo.
    RemoteUncertain,
    RemoteOwnPull,
    RemoteAlreadyExists,
    RemoteNothingToMerge,
    RemoteRunState,
    RemoteRejected,
    Internal,
}

/// Qué está haciendo la aplicación con GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "SyncActivity")]
pub struct SyncActivityDto {
    /// Hay datos pidiéndose ahora.
    pub syncing: bool,
    /// Se está atendiendo un «actualizar ahora».
    pub refreshing: bool,
    /// Puesta al día en varias tandas: datos leídos de `total`. Con `total` 0 no hay ninguna.
    pub done: u32,
    pub total: u32,
}

/// Respuesta a «actualizar ahora».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SyncRequest")]
pub struct SyncRequestDto {
    /// `false`: se ignora porque el anterior es muy reciente.
    pub accepted: bool,
    /// Cuánto falta para que se atienda otro; 0 si se ha aceptado.
    pub retry_after_secs: u32,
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
