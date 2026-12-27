//! Resumen: «todo bien» y color del icono de la bandeja del sistema.

use std::time::Duration;

use crate::inbox::{InboxItem, Priority};
use crate::sync::SyncState;
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconColor {
    Red,
    Yellow,
    Green,
}

/// Bandeja vacía y último intento correcto en todas las fuentes.
///
/// `sources` debe traer todas las fuentes esperadas; sin ninguna no se puede afirmar nada.
#[must_use]
pub fn all_good(items: &[InboxItem], sources: &[SyncState]) -> bool {
    items.is_empty() && !sources.is_empty() && sources.iter().all(SyncState::last_attempt_succeeded)
}

/// Rojo: secreto, alerta crítica o CI rota. Amarillo: otro elemento o datos caducados.
#[must_use]
pub fn icon_color(
    items: &[InboxItem],
    sources: &[SyncState],
    now: Timestamp,
    max_age: Duration,
) -> IconColor {
    let urgent = items
        .iter()
        .any(|item| item.priority() <= Priority::BrokenDefaultBranch);
    if urgent {
        IconColor::Red
    } else if !items.is_empty()
        || sources.is_empty()
        || sources.iter().any(|source| !source.is_fresh(now, max_age))
    {
        IconColor::Yellow
    } else {
        IconColor::Green
    }
}
