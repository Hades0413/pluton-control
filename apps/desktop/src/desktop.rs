//! Lo que depende del escritorio: si la ventana se ve y abrir enlaces.

use std::env;
use std::io;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::release;
use crate::session::Session;

/// Respaldo por si algún cambio de la ventana no llega como evento (en Linux no hay uno para «oculta»).
const RECHECK: Duration = Duration::from_secs(2);

/// Oculta o minimizada no se ve; si no se sabe, se da por visible.
fn shown(visible: tauri::Result<bool>, minimized: tauri::Result<bool>) -> bool {
    visible.unwrap_or(true) && !minimized.unwrap_or(false)
}

/// Cuándo volver a mirar sin que nadie avise. Con la ventana oculta, nunca: solo la aplicación puede enseñarla
/// ([`crate::show_main_window`] y el aviso de la bandeja) y entonces avisa; así, en reposo no se despierta nada.
fn recheck(visible: &tauri::Result<bool>) -> Option<Duration> {
    (!matches!(visible, Ok(false))).then_some(RECHECK)
}

/// Mantiene al día la visibilidad que frena el sondeo, hasta que la aplicación se cierra.
pub fn follow_visibility<R: Runtime>(app: AppHandle<R>, session: Arc<Session>) {
    tauri::async_runtime::spawn(async move {
        loop {
            // Sin ventana no hay nada que mirar hasta que se vuelva a crear, que avisa.
            let mut wait = None;
            let mut hidden = false;
            if let Some(window) = app.get_webview_window("main") {
                let visible = window.is_visible();
                wait = recheck(&visible);
                hidden = matches!(visible, Ok(false));
                let shown = shown(visible, window.is_minimized());
                if !session.set_visible(shown) {
                    break;
                }
                if shown && session.take_news() {
                    crate::tell_new_data(&app);
                }
            } else if !session.set_visible(false) {
                break;
            }
            match wait {
                Some(wait) => tokio::select! {
                    () = session.window_changed.notified() => {}
                    () = tokio::time::sleep(wait) => {}
                },
                None if hidden => tokio::select! {
                    () = session.window_changed.notified() => {}
                    () = tokio::time::sleep(release::AFTER) => {
                        if let Err(error) = app.emit(release::ASK, ()) {
                            tracing::warn!(%error, "the hidden window could not be asked");
                        }
                    }
                },
                None => session.window_changed.notified().await,
            }
        }
    });
}

/// Con el navegador del sistema. La dirección llega ya validada y va como un solo argumento, sin intérprete.
pub fn open_in_browser(url: &str) -> io::Result<()> {
    let mut command = Command::new("xdg-open");
    for (name, _) in env::vars_os().filter(|(name, _)| crate::lean::is_ours(name)) {
        command.env_remove(name);
    }
    let mut child = command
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
    use super::{RECHECK, recheck, shown};

    #[test]
    fn only_a_window_we_hid_is_not_looked_at_again() {
        assert_eq!(recheck(&Ok(false)), None);
        assert_eq!(recheck(&Ok(true)), Some(RECHECK));
        assert_eq!(
            recheck(&Err(tauri::Error::FailedToReceiveMessage)),
            Some(RECHECK)
        );
    }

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
