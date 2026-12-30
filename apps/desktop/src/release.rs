//! Soltar la ventana cuando lleva un rato oculta: su proceso web es casi toda la memoria de la aplicación. Se vuelve a
//! crear al pedirla, donde estaba. Lo que estaba a la vista se guarda solo en memoria.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Map, Value};
use tauri::{Manager, Runtime, State, WebviewWindow};

use crate::session::Session;
use crate::settings::Desktop;

/// Cuánto lleva oculta antes de preguntarle si se puede soltar.
pub const AFTER: Duration = Duration::from_mins(10);
/// Se le pregunta a la ventana: con un diálogo abierto o una descarga en marcha no contesta y se queda.
pub const ASK: &str = "release-asked";
/// Filtros y grupos abiertos ocupan mucho menos.
const MAX_SCREEN: usize = 64 * 1024;

#[derive(Default)]
struct Kept {
    released: bool,
    /// Pedida mientras aún se estaba soltando: se crea en cuanto acabe.
    reopen: bool,
    screen: Map<String, Value>,
}

/// La pantalla de la ventana soltada.
#[derive(Default)]
pub struct Screen(Mutex<Kept>);

/// Un objeto JSON de tamaño razonable; cualquier otra cosa se rechaza.
fn parse(state: &str) -> Option<Map<String, Value>> {
    if state.len() > MAX_SCREEN {
        return None;
    }
    serde_json::from_str(state).ok()
}

impl Screen {
    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn release(&self, screen: Map<String, Value>) {
        *self.lock() = Kept {
            released: true,
            reopen: false,
            screen,
        };
    }

    /// Sin ventana a propósito: la aplicación sigue en la bandeja.
    pub fn released(&self) -> bool {
        self.lock().released
    }

    /// Lo que hay que abrir al volver, si ahora no hay ventana a la que decírselo.
    pub fn open_later(&self, item: Option<&str>) -> bool {
        let mut kept = self.lock();
        if kept.released {
            kept.screen
                .insert("open".to_owned(), item.map_or(Value::Null, Value::from));
        }
        kept.released
    }

    pub fn reopen_when_released(&self) {
        self.lock().reopen = true;
    }

    pub fn take_reopen(&self) -> bool {
        std::mem::take(&mut self.lock().reopen)
    }

    /// Ya hay ventana.
    pub fn clear(&self) {
        *self.lock() = Kept::default();
    }

    /// Lo que se ejecuta al crear la ventana. Va como texto JSON: no puede convertirse en código. Se conserva hasta
    /// [`Self::clear`]: si no se puede crear, el siguiente intento vuelve al mismo sitio.
    pub fn script(&self) -> Option<String> {
        let kept = self.lock();
        kept.released
            .then(|| serde_json::to_string(&kept.screen).ok())
            .flatten()
            .and_then(|json| serde_json::to_string(&json).ok())
            .map(|text| format!("window.__PLUTON_SCREEN__={text};"))
    }
}

/// La respuesta de la ventana a [`ASK`]: dónde estaba. Si mientras tanto se ha vuelto a enseñar, no se suelta.
#[tauri::command]
pub async fn release_window<R: Runtime>(
    window: WebviewWindow<R>,
    desktop: State<'_, Arc<Desktop>>,
    screen: State<'_, Arc<Screen>>,
    state: String,
) -> Result<bool, ()> {
    let Some(kept) = parse(&state) else {
        return Ok(false);
    };
    // Sin bandeja no habría forma de volver.
    if !desktop.tray_ready() {
        return Ok(false);
    }
    let screen = Arc::clone(screen.inner());
    let app = window.app_handle().clone();
    // En el hilo principal, donde también se enseña: no puede haber una carrera entre las dos cosas.
    let done = app.run_on_main_thread(move || {
        if !matches!(window.is_visible(), Ok(false)) {
            return;
        }
        screen.release(kept);
        window.state::<Arc<Session>>().clear_watches();
        if let Err(error) = window.destroy() {
            screen.clear();
            tracing::warn!(%error, "the hidden window could not be released");
        }
    });
    Ok(done.is_ok())
}

#[cfg(test)]
mod tests {
    use super::{MAX_SCREEN, Screen, parse};

    #[test]
    fn only_a_small_json_object_is_kept() {
        assert!(parse(r##"{"hash":"#/ci"}"##).is_some());
        for bad in ["", "[]", "1", "{", "alert(1)"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        let large = format!(r#"{{"a":"{}"}}"#, "x".repeat(MAX_SCREEN));
        assert!(parse(&large).is_none());
    }

    #[test]
    fn what_was_on_screen_comes_back_and_never_as_code() {
        let screen = Screen::default();
        assert_eq!(screen.script(), None);
        assert!(!screen.open_later(Some("alert:1:1")));

        screen.release(parse(r#"{"search":"\"};alert(1)//"}"#).unwrap());
        assert!(screen.released());
        assert!(screen.open_later(Some("alert:1:1")));
        let script = screen.script().unwrap();

        let text = script
            .strip_prefix("window.__PLUTON_SCREEN__=")
            .and_then(|rest| rest.strip_suffix(';'))
            .unwrap();
        let json: String = serde_json::from_str(text).unwrap();
        let back = parse(&json).unwrap();
        assert_eq!(back["search"], "\"};alert(1)//");
        assert_eq!(back["open"], "alert:1:1");
        assert_eq!(screen.script(), Some(script.clone()));
        screen.reopen_when_released();
        assert!(screen.take_reopen() && !screen.take_reopen());
        screen.clear();
        assert!(!screen.released());
        assert_eq!(screen.script(), None);
    }
}
