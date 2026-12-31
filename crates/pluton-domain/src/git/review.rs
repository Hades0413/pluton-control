//! La revisión de seguridad de un repositorio local, antes de subir: claves, archivos y flujos de riesgo, que se miran
//! aquí mismo, y dependencias con vulnerabilidades publicadas, que se preguntan aparte.

use crate::alert::Severity;

/// Hallazgos que se enseñan como mucho.
pub const MAX_FINDINGS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewScope {
    /// Los commits que aún no están en ningún remoto.
    Outgoing,
    /// Todo lo que sigue git, tal como está en la carpeta, más esos commits.
    All,
    /// Además, los commits que ya están en un remoto.
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FindingKind {
    /// Una credencial inconfundible en una línea.
    Secret,
    /// Un archivo que suele guardar credenciales.
    SensitiveFile,
    /// Una credencial en un commit ya subido: darla por perdida.
    LeakedSecret,
    /// Un archivo de credenciales en un commit ya subido.
    LeakedFile,
    /// Un flujo que ejecuta el código de un PR ajeno con permisos.
    UntrustedCode,
    /// Un flujo sin límite de permisos.
    BroadPermissions,
    /// Una acción que no está fijada a un commit.
    UnpinnedAction,
    /// Una orden de un flujo lleva dentro un texto que escribe cualquiera.
    ScriptInjection,
    /// Una contraseña escrita en el código o en unos ajustes.
    HardcodedPassword,
    /// No se comprueba con quién se habla.
    InsecureTls,
    /// Una consulta o una orden montada con texto.
    CodeInjection,
    /// HTML que entra sin limpiar.
    UnsafeHtml,
    /// Ajustes de desarrollo o abiertos a cualquiera.
    OpenSettings,
    /// Un resumen o cifrado que ya no protege.
    WeakCrypto,
    /// Un contenedor con más poder del necesario.
    UnsafeContainer,
    /// Una imagen sin versión.
    UnpinnedImage,
}

impl FindingKind {
    #[must_use]
    pub const fn severity(self) -> Severity {
        match self {
            Self::Secret | Self::LeakedSecret => Severity::Critical,
            Self::SensitiveFile
            | Self::LeakedFile
            | Self::UntrustedCode
            | Self::ScriptInjection
            | Self::HardcodedPassword
            | Self::InsecureTls
            | Self::CodeInjection => Severity::High,
            Self::BroadPermissions
            | Self::UnsafeHtml
            | Self::OpenSettings
            | Self::UnsafeContainer => Severity::Medium,
            Self::UnpinnedAction | Self::WeakCrypto | Self::UnpinnedImage => Severity::Low,
        }
    }

    /// Una clave o su archivo: cierto, no un indicio.
    #[must_use]
    pub const fn is_credential(self) -> bool {
        matches!(
            self,
            Self::Secret | Self::SensitiveFile | Self::LeakedSecret | Self::LeakedFile
        )
    }

    /// Subirlo ya no tiene vuelta atrás: se para antes.
    #[must_use]
    pub const fn stops_push(self) -> bool {
        matches!(self, Self::Secret | Self::SensitiveFile)
    }
}

/// Nunca lleva la credencial, ni en parte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: FindingKind,
    /// Con las credenciales del nombre tapadas.
    pub path: String,
    pub line: Option<u32>,
    /// El commit que lo añadió; `None` si es de la carpeta.
    pub commit: Option<String>,
    /// Ya no está en la versión actual, pero al subir iría en el historial.
    pub only_history: bool,
    /// La acción o la regla que saltó, si dice algo más que la clase.
    pub detail: Option<String>,
}

/// Un archivo de versiones exactas que se sabe leer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lockfile {
    pub path: String,
    pub ecosystem: PackageEcosystem,
    pub packages: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// Commits sin subir que se han mirado.
    pub commits: u32,
    /// Los más graves primero.
    pub findings: Vec<Finding>,
    /// Los que no caben en la lista.
    pub more: u32,
    /// `false` si algo no se ha podido mirar entero: que no salga nada no significa que no lo haya.
    pub complete: bool,
    pub lockfiles: Vec<Lockfile>,
    /// Dependencias declaradas sin versiones exactas, o en un formato que no se lee.
    pub unread: Vec<String>,
}

/// Como los llama la base de avisos de GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PackageEcosystem {
    Npm,
    Rust,
    Pip,
    Go,
    Composer,
    Rubygems,
    Nuget,
    Pub,
}

/// Un paquete público con su versión exacta.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Package {
    pub ecosystem: PackageEcosystem,
    pub name: String,
    pub version: String,
}

/// Un tramo de versiones afectadas de un aviso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffectedRange {
    pub ecosystem: PackageEcosystem,
    pub name: String,
    /// `>= 1.0.0, < 1.2.3`.
    pub range: String,
    pub fixed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advisory {
    pub ghsa: String,
    pub cve: Option<String>,
    /// `None` si aún no la tiene.
    pub severity: Option<Severity>,
    pub summary: String,
    pub url: String,
    pub malware: bool,
    pub affected: Vec<AffectedRange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vulnerability {
    pub package: Package,
    /// Los archivos de versiones donde está.
    pub paths: Vec<String>,
    pub ghsa: String,
    pub cve: Option<String>,
    pub severity: Option<Severity>,
    pub summary: String,
    pub url: String,
    pub malware: bool,
    /// La primera versión que lo arregla.
    pub fixed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyReport {
    /// Paquetes preguntados.
    pub packages: u32,
    /// Los que no son de un registro público: no se preguntan, para no dar su nombre.
    pub skipped: u32,
    /// Las más graves primero.
    pub vulnerabilities: Vec<Vulnerability>,
    /// `false` si faltan por preguntar o alguna versión no se ha entendido.
    pub complete: bool,
}
