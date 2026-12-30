use clap::{Parser, Subcommand};
use pluton_domain::account::looks_like_token;

/// Plutón Control en la terminal. Sin orden, `pluton` equivale a `pluton today`.
#[derive(Debug, Parser)]
#[command(name = "pluton", version)]
pub struct Cli {
    /// Salida en JSON.
    #[arg(long, global = true)]
    pub json: bool,
    /// No sincronizar: solo leer la caché.
    #[arg(long, global = true)]
    pub offline: bool,
    /// Solo lo de este propietario conectado (en `today`, `repos` y `ci`).
    #[arg(long = "owner", global = true, value_name = "PROPIETARIO")]
    pub only_owner: Option<String>,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Lo que necesita tu atención, por orden de prioridad.
    Today {
        /// Incluir lo pospuesto u oculto desde la aplicación.
        #[arg(long)]
        all: bool,
    },
    /// Salud de cada repositorio.
    Repos,
    /// Ejecuciones de CI en marcha y la última de cada flujo.
    Ci,
    /// Cuentas conectadas.
    #[command(subcommand)]
    Account(AccountCommand),
    /// Asistente de IA de solo lectura, con tu clave (apagado por defecto: `assistant = true` en config.toml).
    #[command(subcommand)]
    Ai(AiCommand),
    /// Escribe la nota semanal en la carpeta elegida (`note_folder` en config.toml). Sin IA.
    Note,
    /// Qué cumple cada repositorio del estándar y qué no, con cómo arreglarlo. No escribe nada en GitHub.
    Audit,
    /// Calendario de caducidades: tokens conectados y lo que has apuntado.
    Expirations {
        /// Además, exportarlo en iCalendar a esta ruta (absoluta, acabada en `.ics`).
        #[arg(long, value_name = "RUTA")]
        ics: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum AiCommand {
    /// Pregunta sobre lo que la aplicación sabe de tus repositorios; sin pregunta, un resumen.
    Ask {
        question: Option<String>,
        /// Solo enseñar exactamente lo que se enviaría.
        #[arg(long)]
        preview: bool,
        /// Enviar sin preguntar aunque sea la primera vez para este destino.
        #[arg(long)]
        yes: bool,
    },
    /// Guarda la clave del proveedor configurado. Se pide sin eco, o se lee de la entrada.
    Key {
        /// Borrar la clave guardada.
        #[arg(long)]
        delete: bool,
    },
    /// Los modelos que ofrece el proveedor configurado.
    Models,
}

#[derive(Debug, Subcommand)]
pub enum AccountCommand {
    /// Conecta un propietario. El token se pide sin eco, o se lee de la entrada si no es un terminal.
    Add {
        owner: String,
        /// Usar la sesión de «Conectar con GitHub» en vez de un token.
        #[arg(long)]
        github: bool,
    },
    /// «Conectar con GitHub»: autoriza este equipo y muestra a qué da acceso.
    Github {
        /// Cerrar la sesión en este equipo.
        #[arg(long)]
        sign_out: bool,
    },
    /// Muestra las cuentas conectadas.
    List,
    /// Borra el token y los datos de una cuenta.
    Remove {
        owner: String,
        /// No pedir confirmación.
        #[arg(long)]
        yes: bool,
    },
}

/// Los errores de `clap` repiten lo escrito. Si ahí puede haber un token (una orden de cuentas, o algo con su forma),
/// se sustituye por un mensaje fijo.
#[must_use]
pub fn parse_error_message(args: &[String]) -> Option<&'static str> {
    if args.iter().any(|arg| looks_like_token(arg)) {
        Some(
            "Argumentos no válidos. El token nunca va como argumento: si lo has escrito en la orden, queda en el \
             historial de la terminal; revócalo en GitHub y crea otro.",
        )
    } else if args.iter().any(|arg| arg == "key") && args.iter().any(|arg| arg == "ai")
        || args
            .iter()
            .any(|arg| arg.starts_with("sk-") || arg.starts_with("AIza"))
    {
        Some(
            "Argumentos no válidos. Uso: pluton ai key [--delete]. La clave nunca va como argumento: si la has \
             escrito en la orden, queda en el historial de la terminal; revócala y crea otra.",
        )
    } else if args.iter().any(|arg| arg == "account") {
        Some(
            "Argumentos no válidos. Uso: pluton account add <propietario> | list | remove <propietario> [--yes]. \
             El token no va como argumento.",
        )
    } else {
        None
    }
}
