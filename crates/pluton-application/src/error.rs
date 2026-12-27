//! Errores de los casos de uso. Son enumeraciones cerradas, sin texto libre: no pueden arrastrar un token.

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
}
