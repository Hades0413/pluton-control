//! Los avisos del escritorio: se mira qué hay nuevo tras cada cambio y, si algo quedó esperando (juntar novedades o el
//! horario de silencio), cuando toque. Sin nada pendiente no hay temporizador.

use std::sync::{Arc, Mutex, PoisonError};

use pluton_adapters::desktop_bus::{self, Notifications};
use pluton_application::{Conditions, Digest};
use pluton_domain::notice::NoticeClass;
use pluton_domain::preferences::Language;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::release::Screen;
use crate::session::Session;
use crate::settings::Desktop;

/// La interfaz abre «Hoy», en el elemento que se indique.
pub const OPEN_TODAY: &str = "open-today";
/// Repositorios que se nombran como mucho en un aviso.
const NAMED: usize = 3;
/// Avisos cuyo clic todavía se atiende.
const REMEMBERED: usize = 20;

/// Lo que abre un aviso: «Hoy», y en él ese elemento si era uno solo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clicked(pub Option<String>);

/// Qué elemento abre cada aviso enviado.
#[derive(Default)]
pub struct Sent(Mutex<Vec<(u32, Option<String>)>>);

impl Sent {
    fn add(&self, id: u32, item: Option<String>) {
        let mut sent = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        sent.retain(|(each, _)| *each != id);
        sent.push((id, item));
        let extra = sent.len().saturating_sub(REMEMBERED);
        sent.drain(..extra);
    }

    /// `None` si ese aviso no es nuestro.
    pub fn clicked(&self, id: u32) -> Option<Clicked> {
        let sent = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        sent.iter()
            .find(|(each, _)| *each == id)
            .map(|(_, item)| Clicked(item.clone()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub body: String,
    pub open: String,
}

/// Los textos salen de los mismos archivos de traducción que la interfaz. Solo clases, cantidades y, si se ha
/// activado, nombres de repositorio.
pub fn message(language: Language, digest: &Digest) -> Message {
    let file = match language {
        Language::Spanish => include_str!("../../../ui/src/locales/es.json"),
        Language::English => include_str!("../../../ui/src/locales/en.json"),
    };
    let all: Value = serde_json::from_str(file).unwrap_or_default();
    let text = |key: &str| {
        let found = all["notice"][key].as_str();
        found.unwrap_or(key).to_owned()
    };
    let mut lines: Vec<String> = digest
        .counts
        .iter()
        .map(|&(class, count)| {
            let name = match class {
                NoticeClass::LeakedSecret => "secrets",
                NoticeClass::CriticalAlert => "critical",
                NoticeClass::BrokenCi => "ci",
                NoticeClass::FailedDeployment => "deployments",
                NoticeClass::Token => "tokens",
            };
            let form = if count == 1 { "one" } else { "other" };
            text(&format!("{name}_{form}")).replace("{{count}}", &count.to_string())
        })
        .collect();
    if !digest.repos.is_empty() {
        let mut names = digest.repos.iter().take(NAMED).cloned().collect::<Vec<_>>();
        let more = digest.repos.len().saturating_sub(NAMED);
        if more > 0 {
            names.push(text("more").replace("{{count}}", &more.to_string()));
        }
        lines.push(names.join(", "));
    }
    Message {
        title: text("title"),
        body: lines.join("\n"),
        open: text("open"),
    }
}

/// Minutos desde la medianoche local.
fn local_minute() -> u16 {
    glib::DateTime::now_local()
        .ok()
        .and_then(|now| u16::try_from(now.hour() * 60 + now.minute()).ok())
        .unwrap_or_default()
}

/// Con la ventana a la vista y con el foco no hace falta avisar.
fn watching(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|window| {
        window.is_visible().unwrap_or(false)
            && window.is_focused().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false)
    })
}

/// Sin bus o sin servicio de avisos la aplicación sigue igual.
pub async fn run(app: AppHandle, changed: Arc<Notify>) {
    let session = Arc::clone(app.state::<Arc<Session>>().inner());
    let desktop = Arc::clone(app.state::<Arc<Desktop>>().inner());
    let Some(bus) = desktop_bus::session_bus_eventually().await else {
        return;
    };
    let Some(notifications) = Notifications::new(&bus).await else {
        return;
    };
    let sent = Arc::new(Sent::default());
    let clicks = notifications.clone();
    let clicked = Arc::clone(&sent);
    let window = app.clone();
    tauri::async_runtime::spawn(async move {
        clicks
            .follow_clicks(|id| {
                let Some(Clicked(item)) = clicked.clicked(id) else {
                    return;
                };
                // Sin ventana a la que decírselo, lo abre al crearse.
                let later = window.state::<Arc<Screen>>().open_later(item.as_deref());
                crate::show_main_window(&window);
                if later {
                    return;
                }
                if let Err(error) = window.emit(OPEN_TODAY, item) {
                    tracing::warn!(%error, "the window could not be told what to open");
                }
            })
            .await;
    });
    loop {
        let conditions = Conditions {
            minute: local_minute(),
            watching: watching(&app),
        };
        let announcement = session.announce(conditions).await.unwrap_or_default();
        if let Some(digest) = announcement.digest {
            let text = message(desktop.preferences().language, &digest);
            let id = notifications
                .send(&text.title, &text.body, &text.open)
                .await;
            if let Some(id) = id {
                sent.add(id, digest.single);
            } else {
                tracing::debug!("there is no notification service");
            }
        }
        if let Some(wait) = announcement.wake_in {
            tokio::select! {
                () = changed.notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
        } else {
            changed.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use pluton_application::Digest;
    use pluton_domain::notice::NoticeClass;
    use pluton_domain::preferences::Language;

    use super::{Clicked, REMEMBERED, Sent, message};

    #[test]
    fn says_class_and_amount_and_names_only_what_it_is_given() {
        let mut digest = Digest {
            counts: vec![
                (NoticeClass::LeakedSecret, 1),
                (NoticeClass::CriticalAlert, 2),
            ],
            repos: vec![],
            single: None,
        };

        let spanish = message(Language::Spanish, &digest);
        assert_eq!(spanish.title, "Plutón Control");
        assert_eq!(spanish.body, "1 secreto filtrado\n2 alertas críticas");

        digest.repos = ["a/1", "a/2", "a/3", "a/4", "a/5"]
            .map(str::to_owned)
            .to_vec();
        let english = message(Language::English, &digest);
        assert_eq!(
            english.body,
            "1 leaked secret\n2 critical alerts\na/1, a/2, a/3, 2 more"
        );
    }

    #[test]
    fn every_class_has_its_text_in_both_languages() {
        for language in [Language::Spanish, Language::English] {
            for class in NoticeClass::ALL {
                for count in [1, 2] {
                    let digest = Digest {
                        counts: vec![(class, count)],
                        repos: vec![],
                        single: None,
                    };
                    let body = message(language, &digest).body;
                    assert!(body.starts_with(&count.to_string()), "{body}");
                }
            }
        }
    }

    #[test]
    fn only_our_recent_notices_are_answered() {
        let sent = Sent::default();
        for id in 0..=u32::try_from(REMEMBERED).unwrap() {
            sent.add(id, Some(id.to_string()));
        }

        assert_eq!(sent.clicked(0), None);
        assert_eq!(sent.clicked(1), Some(Clicked(Some("1".to_owned()))));
        assert_eq!(sent.clicked(999), None);
    }
}
