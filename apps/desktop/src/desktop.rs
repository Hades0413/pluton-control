//! Lo que depende del escritorio: si la ventana se ve y abrir enlaces.

use std::io;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime};

use crate::session::Session;

/// Respaldo por si algún cambio de la ventana no llega como evento (en Linux no hay uno para «oculta»).
const RECHECK: Duration = Duration::from_secs(2);

/// Oculta o minimizada no se ve; si no se sabe, se da por visible.
fn shown(visible: tauri::Result<bool>, minimized: tauri::Result<bool>) -> bool {
    visible.unwrap_or(true) && !minimized.unwrap_or(false)
}

/// Mantiene al día la visibilidad que frena el sondeo, hasta que la aplicación se cierra.
pub fn follow_visibility<R: Runtime>(app: AppHandle<R>, session: Arc<Session>) {
    tauri::async_runtime::spawn(async move {
        loop {
            if let Some(window) = app.get_webview_window("main")
                && !session.set_visible(shown(window.is_visible(), window.is_minimized()))
            {
                break;
            }
            tokio::select! {
                () = session.window_changed.notified() => {}
                () = tokio::time::sleep(RECHECK) => {}
            }
        }
    });
}

/// Con el navegador del sistema. La dirección llega ya validada y va como un solo argumento, sin intérprete.
pub fn open_in_browser(url: &str) -> io::Result<()> {
    let mut child = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Recoger el proceso al acabar, sin esperar aquí.
    thread::spawn(move || {
        if !child.wait().is_ok_and(|status| status.success()) {
            tracing::warn!("the browser did not open the link");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn hidden_and_minimized_windows_are_not_shown() {
        assert!(shown(Ok(true), Ok(false)));
        assert!(!shown(Ok(false), Ok(false)));
        assert!(!shown(Ok(true), Ok(true)));
        assert!(shown(
            Err(tauri::Error::WindowNotFound),
            Err(tauri::Error::WindowNotFound)
        ));
    }
}
