//! `pluton`: los mismos casos de uso que la app de escritorio, en la terminal.
//!
//! La salida estándar solo lleva datos; los avisos y el progreso van a la de error.

#[cfg(not(target_os = "linux"))]
compile_error!("por ahora la CLI solo admite Linux (usa el Secret Service)");

mod args;
mod assistant;
mod commands;
mod github_app;
mod input;
mod planning;
mod render;
mod text;

pub use args::{AccountCommand, AiCommand, Cli, Command, parse_error_message};
pub use assistant::{Extra, run_extra};
pub use commands::{App, Streams, run};
pub use input::{Input, InputError, StdinInput, read_token};
pub use planning::run_planning;
pub use text::describe;

/// Códigos de salida. Están documentados en el README.
pub mod exit {
    pub const OK: u8 = 0;
    /// Error: caché, configuración, red al conectar una cuenta…
    pub const FAILURE: u8 = 1;
    /// Órdenes o argumentos mal escritos.
    pub const USAGE: u8 = 2;
    /// Se muestran datos, pero faltan o alguna fuente falló.
    pub const INCOMPLETE: u8 = 3;
    /// Token no válido o llavero bloqueado o no disponible.
    pub const ACCESS: u8 = 4;
    /// Interrumpido con Ctrl-C o SIGTERM.
    pub const INTERRUPTED: u8 = 130;
}
