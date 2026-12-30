//! Descargar el paquete de una versión nueva, porque la persona lo pide, y comprobarlo antes de ofrecer abrirlo. No
//! instala nada ni pide privilegios.
//!
//! El SHA-256 se compara con el `SHA256SUMS` de la misma publicación (y con el `digest` de la API, si lo da): demuestra
//! que el archivo llegó entero y es el que la publicación anuncia, **no** quién lo compiló. Eso lo dice la atestación,
//! que se comprueba a mano.

use std::path::PathBuf;

use pluton_domain::release::{MAX_PACKAGE, Package, listed_sha256, package_name};

use crate::error::AppError;
use crate::ports::{FetchError, PackageSource, PackageVault, PackageWriter, ReleaseSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    /// La aplicación no se instaló desde el `.deb` o no hay paquete para esta arquitectura.
    #[error("this installation cannot be updated from the application")]
    Unsupported,
    /// No hay una versión más nueva, o le falta el paquete o `SHA256SUMS`.
    #[error("there is nothing newer that can be downloaded")]
    Unavailable,
    /// Lo descargado no coincide con lo anunciado.
    #[error("the package does not match its checksum")]
    Unverified,
    #[error("the package could not be written")]
    NotSaved,
    #[error("GitHub did not deliver the package")]
    Source(FetchError),
}

impl From<InstallError> for AppError {
    fn from(error: InstallError) -> Self {
        match error {
            InstallError::Source(source) => Self::Source(source),
            _ => Self::NotFound,
        }
    }
}

/// Un paquete descargado y comprobado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyPackage {
    pub version: String,
    pub path: PathBuf,
    pub sha256: String,
}

pub struct DownloadUpdate<'a, S, V> {
    pub source: &'a S,
    pub vault: &'a V,
    /// La versión instalada.
    pub current: &'a str,
}

impl<S: ReleaseSource + PackageSource, V: PackageVault> DownloadUpdate<'_, S, V> {
    /// `progress` recibe los bytes recibidos y el total. Si el futuro se abandona (cancelar), lo escrito a medias se
    /// borra.
    ///
    /// # Errors
    ///
    /// Ver [`InstallError`].
    pub async fn execute(
        &self,
        progress: impl Fn(u64, u64) + Send + Sync,
    ) -> Result<ReadyPackage, InstallError> {
        let arch = self.vault.arch().ok_or(InstallError::Unsupported)?;
        let latest = self
            .source
            .latest_release()
            .await
            .map_err(InstallError::Source)?
            // Nunca una versión igual o anterior.
            .filter(|release| release.is_newer_than(self.current))
            .ok_or(InstallError::Unavailable)?;
        let name = package_name(&latest.version, arch);
        let package: Package = self
            .source
            .package(&latest.version, &name)
            .await
            .map_err(InstallError::Source)?
            .ok_or(InstallError::Unavailable)?;
        if package.size == 0 || package.size > MAX_PACKAGE {
            return Err(InstallError::Unavailable);
        }
        let sums = self
            .source
            .sums(&package.version)
            .await
            .map_err(InstallError::Source)?;
        let expected = listed_sha256(&sums, &name).ok_or(InstallError::Unverified)?;
        if package
            .digest
            .as_ref()
            .is_some_and(|digest| *digest != expected)
        {
            return Err(InstallError::Unverified);
        }

        let mut writer = self
            .vault
            .create(&name)
            .map_err(|_| InstallError::NotSaved)?;
        let mut received = 0_u64;
        let mut saved = true;
        progress(0, package.size);
        let downloaded = self
            .source
            .download(&package.version, &name, package.size, |chunk| {
                saved = writer.write(chunk).is_ok();
                received = received.saturating_add(chunk.len() as u64);
                progress(received, package.size);
                saved
            })
            .await;
        if !saved {
            return Err(InstallError::NotSaved);
        }
        downloaded.map_err(InstallError::Source)?;
        if received != package.size {
            return Err(InstallError::Unverified);
        }
        // Solo con la suma correcta el archivo recibe su nombre.
        let path = writer.finish(&expected)?;
        Ok(ReadyPackage {
            version: package.version,
            path,
            sha256: expected,
        })
    }
}

/// Antes de abrirlo con el instalador: que siga siendo más nuevo y el mismo archivo que se comprobó.
///
/// # Errors
///
/// Si ya no lo es.
pub fn verify_package<V: PackageVault>(
    vault: &V,
    current: &str,
    ready: &ReadyPackage,
) -> Result<(), InstallError> {
    let newer = pluton_domain::release::is_newer(&ready.version, current);
    if vault.arch().is_none() {
        return Err(InstallError::Unsupported);
    }
    if !newer {
        return Err(InstallError::Unavailable);
    }
    match vault.sha256(&ready.path) {
        Ok(found) if found == ready.sha256 => Ok(()),
        _ => Err(InstallError::Unverified),
    }
}
