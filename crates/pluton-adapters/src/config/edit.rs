//! Cambios en `labels.toml` desde la aplicación. Conserva comentarios y orden, comprueba el resultado con el mismo
//! lector estricto antes de sustituir el archivo y, si está roto, no escribe nada.

use pluton_domain::labels::{Label, LabelRules, Scope};
use toml_edit::{Array, DocumentMut, Item, RawString, Table, Value};

/// Qué se quiere cambiar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelsEdit {
    Exclude(Scope),
    /// Quita la exclusión escrita para exactamente eso.
    Include(Scope),
    /// Las etiquetas escritas para exactamente eso; vacío las quita.
    SetLabels(Scope, Vec<Label>),
}

/// Por qué no se puede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditRefused {
    /// Lo cubre una entrada de todo el propietario: no se reescribe.
    CoveredByOwner,
    /// El archivo no se puede editar sin arriesgar lo que dice.
    Unsafe,
}

/// Cómo se escribe un alcance.
fn text_of(scope: &Scope) -> String {
    match scope {
        Scope::Owner(owner) => owner.clone(),
        Scope::Repo { owner, name } => format!("{owner}/{name}"),
    }
}

fn same(written: &str, scope: &Scope) -> bool {
    written.eq_ignore_ascii_case(&text_of(scope))
}

fn has_comment(raw: Option<&RawString>) -> bool {
    raw.and_then(RawString::as_str)
        .is_some_and(|text| text.contains('#'))
}

fn prefix(value: &Value) -> String {
    let raw = value.decor().prefix().and_then(RawString::as_str);
    raw.unwrap_or_default().to_owned()
}

/// Añade al final respetando el estilo: en una lista de varias líneas, una línea más.
fn push(list: &mut Array, text: String) {
    let mut value = Value::from(text);
    let previous = list
        .len()
        .checked_sub(1)
        .and_then(|at| list.get(at))
        .map(prefix);
    if let Some(before) = previous {
        match before.rfind('\n') {
            Some(at) => {
                value.decor_mut().set_prefix(before[at..].to_owned());
                // Lo que colgaba tras el último elemento (un comentario) sigue antes del nuevo.
                let trailing = list.trailing().as_str().unwrap_or_default().to_owned();
                if trailing.contains('#') {
                    let indent = &before[at..];
                    value
                        .decor_mut()
                        .set_prefix(format!("{}{indent}", trailing.trim_end()));
                    list.set_trailing("\n");
                }
                list.set_trailing_comma(true);
            }
            None => value.decor_mut().set_prefix(" "),
        }
    }
    list.push_formatted(value);
}

/// Quita los elementos iguales a `scope` sin llevarse sus comentarios.
fn remove(list: &mut Array, scope: &Scope) {
    let found = |list: &Array| {
        list.iter()
            .position(|value| value.as_str().is_some_and(|text| same(text, scope)))
    };
    while let Some(at) = found(list) {
        let gone = list.remove(at);
        let before = prefix(&gone);
        if !before.contains('#') {
            continue;
        }
        let kept = before.trim_end();
        if let Some(next) = list.get_mut(at) {
            let after = prefix(next);
            next.decor_mut().set_prefix(format!("{kept}{after}"));
        } else {
            let trailing = list.trailing().as_str().unwrap_or_default().to_owned();
            list.set_trailing(format!("{kept}{trailing}\n"));
        }
    }
}

fn exclude_list(document: &mut DocumentMut) -> Result<&mut Array, EditRefused> {
    let root = document.as_table_mut();
    let item = root
        .entry("exclude")
        .or_insert_with(|| Item::Value(Array::new().into()));
    item.as_array_mut().ok_or(EditRefused::Unsafe)
}

fn set_labels(
    document: &mut DocumentMut,
    scope: &Scope,
    labels: &[Label],
) -> Result<(), EditRefused> {
    let root = document.as_table_mut();
    if labels.is_empty() && !root.contains_key("labels") {
        return Ok(());
    }
    let item = root.entry("labels").or_insert_with(|| {
        let mut table = Table::new();
        table.decor_mut().set_prefix("\n");
        Item::Table(table)
    });
    let written: Array = labels
        .iter()
        .map(|label| match label {
            Label::Work => "work",
            Label::Client => "client",
        })
        .collect();
    let table = item.as_table_like_mut().ok_or(EditRefused::Unsafe)?;
    let keys: Vec<String> = table
        .iter()
        .filter(|(key, _)| same(key, scope))
        .map(|(key, _)| key.to_owned())
        .collect();
    if labels.is_empty() {
        for key in &keys {
            // Sin la clave se iría su comentario: con uno encima o al lado, mejor que lo haga la persona.
            let commented = table
                .key(key)
                .is_some_and(|found| has_comment(found.leaf_decor().prefix()))
                || table
                    .get(key)
                    .and_then(Item::as_value)
                    .is_some_and(|value| has_comment(value.decor().suffix()));
            if commented {
                return Err(EditRefused::Unsafe);
            }
            table.remove(key);
        }
        return Ok(());
    }
    if keys.is_empty() {
        table.insert(&text_of(scope), Item::Value(written.into()));
        return Ok(());
    }
    for key in &keys {
        let current = table.get_mut(key).and_then(Item::as_value_mut);
        let current = current.ok_or(EditRefused::Unsafe)?;
        let decor = current.decor().clone();
        *current = written.clone().into();
        *current.decor_mut() = decor;
    }
    Ok(())
}

/// El texto nuevo, o `None` si no hay nada que cambiar.
pub fn apply(
    text: &str,
    rules: &LabelRules,
    change: &LabelsEdit,
) -> Result<Option<String>, EditRefused> {
    let mut document: DocumentMut = text.parse().map_err(|_| EditRefused::Unsafe)?;
    match change {
        LabelsEdit::Exclude(scope) => {
            let covered = match scope {
                Scope::Owner(owner) => rules.is_owner_excluded(owner),
                Scope::Repo { owner, .. } if rules.is_owner_excluded(owner) => {
                    return Err(EditRefused::CoveredByOwner);
                }
                Scope::Repo { owner, name } => rules.is_excluded(owner, name),
            };
            if covered {
                return Ok(None);
            }
            push(exclude_list(&mut document)?, text_of(scope));
        }
        LabelsEdit::Include(scope) => {
            if let Scope::Repo { owner, .. } = scope
                && rules.is_owner_excluded(owner)
            {
                return Err(EditRefused::CoveredByOwner);
            }
            if document.get("exclude").is_none() {
                return Ok(None);
            }
            remove(exclude_list(&mut document)?, scope);
        }
        LabelsEdit::SetLabels(scope, labels) => set_labels(&mut document, scope, labels)?,
    }
    let edited = document.to_string();
    Ok((edited != text).then_some(edited))
}

/// Si las reglas nuevas dicen justo lo que se pidió y no han perdido nada más.
pub fn is_as_asked(before: &LabelRules, after: &LabelRules, change: &LabelsEdit) -> bool {
    let is = |scope: &Scope, wanted: &Scope| same(&text_of(scope), wanted);
    let others = |rules: &LabelRules, skip: &Scope| {
        let excluded: Vec<String> = rules
            .excluded
            .iter()
            .filter(|scope| !is(scope, skip))
            .map(|scope| text_of(scope).to_ascii_lowercase())
            .collect();
        let mut labels: Vec<(String, Label)> = rules
            .labels
            .iter()
            .filter(|(scope, _)| !is(scope, skip))
            .map(|(scope, label)| (text_of(scope).to_ascii_lowercase(), *label))
            .collect();
        labels.sort_unstable();
        (excluded, labels)
    };
    let excluded =
        |rules: &LabelRules, scope: &Scope| rules.excluded.iter().any(|each| is(each, scope));
    let labelled = |rules: &LabelRules, scope: &Scope| {
        let mut labels: Vec<Label> = rules
            .labels
            .iter()
            .filter(|(each, _)| is(each, scope))
            .map(|&(_, label)| label)
            .collect();
        labels.sort_unstable();
        labels.dedup();
        labels
    };
    match change {
        LabelsEdit::Exclude(scope) => {
            excluded(after, scope)
                && others(after, scope).0 == others(before, scope).0
                && labelled(after, scope) == labelled(before, scope)
                && others(after, scope).1 == others(before, scope).1
        }
        LabelsEdit::Include(scope) => {
            !excluded(after, scope)
                && others(after, scope) == others(before, scope)
                && labelled(after, scope) == labelled(before, scope)
        }
        LabelsEdit::SetLabels(scope, wanted) => {
            let mut wanted = wanted.clone();
            wanted.sort_unstable();
            wanted.dedup();
            labelled(after, scope) == wanted
                && others(after, scope) == others(before, scope)
                && excluded(after, scope) == excluded(before, scope)
        }
    }
}
