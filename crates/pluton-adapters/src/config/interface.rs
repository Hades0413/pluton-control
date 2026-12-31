//! Las claves de `config.toml` que recuerda la interfaz. Tolerante como el resto: lo que no se entiende se avisa.

use std::collections::BTreeMap;

use pluton_domain::interface::{
    InterfaceSettings, MAX_VIEWS, Module, PAGE_SIZES, SavedView, ViewScreen, is_selection,
};
use toml_edit::{Array, InlineTable, Item, Value};

pub(super) const KEYS: [&str; 9] = [
    "selected_owner",
    "page_size",
    "show_help",
    "review_dependencies",
    "act_on_labeled",
    "start_screen",
    "module_order",
    "hidden_modules",
    "saved_views",
];

const MODULES: [(&str, Module); 11] = [
    ("today", Module::Today),
    ("repos", Module::Repos),
    ("ci", Module::Ci),
    ("pulls", Module::Pulls),
    ("calendar", Module::Calendar),
    ("trends", Module::Trends),
    ("assistant", Module::Assistant),
    ("pc", Module::Pc),
    ("git", Module::Git),
    ("guide", Module::Guide),
    ("settings", Module::Settings),
];
const SCREENS: [(&str, ViewScreen); 2] =
    [("today", ViewScreen::Today), ("repos", ViewScreen::Repos)];

fn named<T: Copy>(table: &[(&str, T)], text: Option<&str>) -> Option<T> {
    let text = text?;
    table
        .iter()
        .find(|(name, _)| *name == text)
        .map(|&(_, value)| value)
}

fn name_of<T: PartialEq>(table: &[(&'static str, T)], value: &T) -> &'static str {
    table
        .iter()
        .find(|(_, each)| each == value)
        .map_or("", |&(name, _)| name)
}

/// Se queda con lo que entiende, sin repetir. `None` si ha habido que ignorar algo.
fn modules(item: &Item, target: &mut Vec<Module>, allowed: fn(Module) -> bool) -> Option<()> {
    let listed = item.as_array()?;
    target.clear();
    for module in listed
        .iter()
        .filter_map(|value| named(&MODULES, value.as_str()))
    {
        if allowed(module) && !target.contains(&module) {
            target.push(module);
        }
    }
    (target.len() == listed.len()).then_some(())
}

fn view(value: &Value) -> Option<SavedView> {
    let table = value.as_inline_table()?;
    let mut filters = BTreeMap::new();
    if let Some(written) = table.get("filters") {
        for (key, value) in written.as_inline_table()? {
            filters.insert(key.to_owned(), value.as_str()?.to_owned());
        }
    }
    Some(SavedView {
        name: table.get("name")?.as_str()?.to_owned(),
        screen: named(&SCREENS, table.get("screen")?.as_str())?,
        filters,
    })
    .filter(SavedView::is_valid)
}

/// Una vista mal escrita no se lleva las demás.
fn views(item: &Item, target: &mut Vec<SavedView>) -> Option<()> {
    let listed = item.as_array()?;
    target.clear();
    for found in listed.iter().filter_map(view) {
        if target.len() < MAX_VIEWS && !target.iter().any(|known| known.same_name(&found)) {
            target.push(found);
        }
    }
    (target.len() == listed.len()).then_some(())
}

/// Lee una clave de [`KEYS`]; `None` si el valor no vale.
pub(super) fn read(key: &str, item: &Item, into: &mut InterfaceSettings) -> Option<()> {
    match key {
        "selected_owner" => item
            .as_str()
            .filter(|owner| is_selection(owner))
            .map(|owner| owner.clone_into(&mut into.selected_owner)),
        "page_size" => item
            .as_integer()
            .and_then(|size| u8::try_from(size).ok())
            .filter(|size| PAGE_SIZES.contains(size))
            .map(|size| into.page_size = size),
        "show_help" => item.as_bool().map(|show| into.show_help = show),
        "review_dependencies" => item.as_bool().map(|on| into.review_dependencies = on),
        "act_on_labeled" => item.as_bool().map(|on| into.act_on_labeled = on),
        "start_screen" => named(&MODULES, item.as_str()).map(|screen| into.start_screen = screen),
        "module_order" => modules(item, &mut into.module_order, |_| true),
        "hidden_modules" => modules(item, &mut into.hidden_modules, Module::can_hide),
        "saved_views" => views(item, &mut into.views),
        _ => None,
    }
}

pub(super) fn module_name(module: Module) -> Value {
    name_of(&MODULES, &module).into()
}

pub(super) fn written_modules(modules: &[Module]) -> Value {
    modules
        .iter()
        .map(|module| name_of(&MODULES, module))
        .collect::<Array>()
        .into()
}

/// Una vista por línea, para que se pueda leer y tocar a mano.
pub(super) fn written_views(views: &[SavedView]) -> Value {
    let mut array = Array::new();
    for view in views {
        let mut table = InlineTable::new();
        table.insert("name", view.name.as_str().into());
        table.insert("screen", name_of(&SCREENS, &view.screen).into());
        let filters: InlineTable = view
            .filters
            .iter()
            .map(|(key, value)| (key.as_str(), Value::from(value.as_str())))
            .collect();
        table.insert("filters", filters.into());
        let mut value = Value::from(table);
        value.decor_mut().set_prefix("\n  ");
        array.push_formatted(value);
    }
    if !array.is_empty() {
        array.set_trailing("\n");
    }
    array.into()
}
