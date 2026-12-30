//! Dibujar sin la tarjeta gráfica: para listas y texto no aporta, y sus bibliotecas ocupan casi la mitad de la memoria
//! de la aplicación. Medido: de 335 a 180 MB, con la misma fluidez.

use std::env;
use std::ffi::OsStr;
use std::os::unix::process::CommandExt as _;
use std::process::Command;

/// La lee `WebKitGTK` al arrancar; es el ajuste que documenta Tauri para los problemas gráficos en Linux.
pub const NO_GPU: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// Con `1`, se usa la gráfica como antes.
const KEEP_GPU: &str = "PLUTON_GPU";

fn needed(no_gpu: Option<&OsStr>, keep_gpu: Option<&OsStr>) -> bool {
    no_gpu.is_none() && keep_gpu.is_none_or(|value| value != "1")
}

/// Se vuelve a ejecutar a sí misma, en el mismo proceso, con el ajuste puesto: cambiar el entorno propio ya en marcha
/// no es seguro. Si no se puede, se sigue con la gráfica.
pub fn restart_without_gpu() {
    if !needed(
        env::var_os(NO_GPU).as_deref(),
        env::var_os(KEEP_GPU).as_deref(),
    ) {
        return;
    }
    let Ok(program) = env::current_exe() else {
        return;
    };
    let error = Command::new(program)
        .args(env::args_os().skip(1))
        .env(NO_GPU, "1")
        .exec();
    tracing::warn!(kind = %error.kind(), "the window will use the graphics card");
}

#[cfg(test)]
mod tests {
    use super::needed;
    use std::ffi::OsStr;

    #[test]
    fn it_restarts_once_and_only_if_nobody_decided_otherwise() {
        let one = Some(OsStr::new("1"));

        assert!(needed(None, None));
        assert!(needed(None, Some(OsStr::new("0"))));
        // Ya reiniciada, o decidido por la persona (también con `0`).
        assert!(!needed(one, None));
        assert!(!needed(Some(OsStr::new("0")), None));
        assert!(!needed(None, one));
    }
}
