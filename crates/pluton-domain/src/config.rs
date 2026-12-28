//! Lo que está mal en los archivos de configuración, para poder decirlo.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFile {
    /// `config.toml`: preferencias.
    Preferences,
    /// `labels.toml`: etiquetas y exclusiones.
    Labels,
}

impl ConfigFile {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Preferences => "config.toml",
            Self::Labels => "labels.toml",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    /// No se puede leer: permisos, enlace roto, no es un archivo o es demasiado grande.
    Unreadable,
    /// Tenía exclusiones y ha desaparecido o se ha quedado vacío con la aplicación en marcha.
    Disappeared,
    /// No es TOML válido.
    Syntax,
    UnknownKey,
    InvalidValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigProblem {
    pub file: ConfigFile,
    pub kind: ProblemKind,
    pub line: Option<u32>,
    /// La clave. En `labels.toml` puede ser un nombre privado: se enseña a la persona, no se registra.
    pub key: Option<String>,
}
