//! Lo que la interfaz recuerda entre arranques: propietario, tamaño de página, pantalla de inicio, menú y vistas
//! guardadas. No decide nada sobre los datos.

use std::collections::BTreeMap;

use crate::account::is_owner_name;

/// Filas por página que se ofrecen.
pub const PAGE_SIZES: [u8; 3] = [25, 50, 100];
pub const MAX_VIEWS: usize = 20;
/// En caracteres.
pub const MAX_VIEW_NAME: usize = 40;
const MAX_FILTERS: usize = 10;
const MAX_FILTER_KEY: usize = 20;
const MAX_FILTER_VALUE: usize = 100;

/// Las secciones del menú, en su orden de fábrica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Module {
    #[default]
    Today,
    Repos,
    /// Los repositorios de este equipo.
    Git,
    Ci,
    /// Los PR abiertos.
    Pulls,
    /// Lo que caduca.
    Calendar,
    Trends,
    Assistant,
    /// «Mi PC».
    Pc,
    /// El manual dentro de la aplicación.
    Guide,
    Settings,
}

impl Module {
    pub const ALL: [Self; 11] = [
        Self::Today,
        Self::Pulls,
        Self::Ci,
        Self::Repos,
        Self::Git,
        Self::Pc,
        Self::Calendar,
        Self::Trends,
        Self::Assistant,
        Self::Guide,
        Self::Settings,
    ];

    /// «Hoy» y «Ajustes» no se pueden ocultar: sin ellos no habría dónde llegar ni cómo volver atrás.
    #[must_use]
    pub fn can_hide(self) -> bool {
        !matches!(self, Self::Today | Self::Settings)
    }
}

/// Dónde se guardan vistas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewScreen {
    Today,
    Repos,
}

/// Unos filtros con nombre. Qué significa cada filtro lo sabe quien filtra; lo que no entienda, no lo aplica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedView {
    pub name: String,
    pub screen: ViewScreen,
    pub filters: BTreeMap<String, String>,
}

impl SavedView {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let name = self.name.chars().count();
        !self.name.trim().is_empty()
            && name <= MAX_VIEW_NAME
            && !self.name.chars().any(char::is_control)
            && self.filters.len() <= MAX_FILTERS
            && self.filters.iter().all(|(key, value)| {
                (1..=MAX_FILTER_KEY).contains(&key.len())
                    && key.bytes().all(|byte| byte.is_ascii_alphabetic())
                    && value.chars().count() <= MAX_FILTER_VALUE
                    && !value.chars().any(char::is_control)
            })
    }

    /// Dos vistas de la misma pantalla no se llaman igual.
    #[must_use]
    pub fn same_name(&self, other: &Self) -> bool {
        self.screen == other.screen && self.name.to_lowercase() == other.name.to_lowercase()
    }
}

/// Si la lista de vistas se puede guardar entera.
#[must_use]
pub fn are_valid_views(views: &[SavedView]) -> bool {
    views.len() <= MAX_VIEWS
        && views.iter().enumerate().all(|(index, view)| {
            view.is_valid() && !views.iter().take(index).any(|known| known.same_name(view))
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceSettings {
    /// El propietario elegido en la cabecera; vacío es todos.
    pub selected_owner: String,
    pub page_size: u8,
    /// «Mostrar explicaciones».
    pub show_help: bool,
    /// Preguntar por las dependencias cada vez que se sube un repositorio local.
    pub review_dependencies: bool,
    /// Actuar en GitHub también en los repositorios etiquetados como de trabajo o de cliente.
    pub act_on_labeled: bool,
    pub start_screen: Module,
    /// Vacío: el de fábrica. Lo que no esté va al final.
    pub module_order: Vec<Module>,
    pub hidden_modules: Vec<Module>,
    pub views: Vec<SavedView>,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            selected_owner: String::new(),
            page_size: PAGE_SIZES[0],
            show_help: true,
            // Enviar los nombres de las dependencias lo decide la persona.
            review_dependencies: false,
            // Lo del trabajo y lo de los clientes no se toca sin activarlo a propósito.
            act_on_labeled: false,
            start_screen: Module::Today,
            module_order: Vec::new(),
            hidden_modules: Vec::new(),
            views: Vec::new(),
        }
    }
}

/// Vacío o un propietario bien escrito.
#[must_use]
pub fn is_selection(owner: &str) -> bool {
    owner.is_empty() || is_owner_name(owner)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{MAX_VIEWS, Module, SavedView, ViewScreen, are_valid_views};

    fn view(name: &str, screen: ViewScreen) -> SavedView {
        SavedView {
            name: name.to_owned(),
            screen,
            filters: BTreeMap::from([("quick".to_owned(), "critical".to_owned())]),
        }
    }

    #[test]
    fn views_have_limits_and_unique_names() {
        let one = view("Uno", ViewScreen::Repos);
        assert!(are_valid_views(&[
            one.clone(),
            view("Uno", ViewScreen::Today)
        ]));
        assert!(!are_valid_views(&[one, view("uno", ViewScreen::Repos)]));
        assert!(!view(" ", ViewScreen::Repos).is_valid());
        assert!(!view(&"x".repeat(41), ViewScreen::Repos).is_valid());
        assert!(view(&"ñ".repeat(40), ViewScreen::Repos).is_valid());
        let many: Vec<_> = (0..=MAX_VIEWS)
            .map(|index| view(&index.to_string(), ViewScreen::Repos))
            .collect();
        assert!(!are_valid_views(&many));
        assert!(are_valid_views(&many[..MAX_VIEWS]));
    }

    #[test]
    fn today_and_settings_cannot_be_hidden() {
        let hideable: Vec<_> = Module::ALL.into_iter().filter(|m| m.can_hide()).collect();
        assert_eq!(
            hideable,
            [
                Module::Pulls,
                Module::Ci,
                Module::Repos,
                Module::Git,
                Module::Pc,
                Module::Calendar,
                Module::Trends,
                Module::Assistant,
                Module::Guide
            ]
        );
    }
}
