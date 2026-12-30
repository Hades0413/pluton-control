//! Errores de los casos de uso. Son enumeraciones cerradas, sin texto libre: no pueden arrastrar un token.

use pluton_domain::sync::SyncError;

use crate::ports::{ConfigError, DataError, FetchError, SecretError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error(transparent)]
    Data(#[from] DataError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Source(#[from] FetchError),
    #[error("there is no stored token for this account")]
    MissingToken,
    #[error("this operation needs an account in the context")]
    AccountRequired,
    #[error("unknown account")]
    AccountNotFound,
    #[error("the owner is in the exclusion list")]
    OwnerExcluded,
    /// No está en la caché, está excluido o queda fuera de la cuenta del contexto.
    #[error("not found")]
    NotFound,
    /// Un secreto filtrado no se oculta sin fecha de vuelta.
    #[error("a leaked secret cannot be hidden without a date")]
    SecretNeedsDate,
}

impl AppError {
    /// Cómo se cuenta a una vista por qué no se actualizó un dato. `None` si el fallo no es de la fuente ni del token.
    #[must_use]
    pub fn sync_error(self) -> Option<SyncError> {
        match self {
            Self::Secret(_) => Some(SyncError::Keyring),
            Self::Source(FetchError::Failed(error)) => Some(error),
            Self::Source(FetchError::NoPermission) => Some(SyncError::Forbidden),
            Self::Source(FetchError::Unavailable) => Some(SyncError::InvalidResponse),
            Self::MissingToken => Some(SyncError::Unauthorized),
            _ => None,
        }
    }
}
