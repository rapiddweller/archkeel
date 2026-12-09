//! The typed edits of the Contract Writer: the one grammar of the edit requests, and how each edit
//! changes the node document of its component. The typed reader checks the result afterwards.

use super::types::WriteError;
use serde::Deserialize;
use serde_json::{json, Value};

/// One position of the layout file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Place {
    pub(super) id: String,
    pub(super) x: f64,
    pub(super) y: f64,
}

/// A typed edit. One operation changes one file.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Edit {
    /// Create the root document of a new Contract. It refuses when a Contract exists.
    InitContract {
        id: String,
        responsibilities: Vec<String>,
    },
    AddComponent {
        directory: String,
        id: String,
        responsibilities: Vec<String>,
    },
    AddResponsibility {
        component: String,
        text: String,
    },
    RemoveResponsibility {
        component: String,
        text: String,
    },
    AddInterface {
        component: String,
        id: String,
        operation: Value,
    },
    AddOperation {
        component: String,
        interface: String,
        operation: Value,
    },
    AddType {
        component: String,
        data_type: Value,
    },
    AddGrant {
        component: String,
        grant: Value,
    },
    AddForbiddenResponsibility {
        component: String,
        text: String,
    },
    RemoveForbiddenResponsibility {
        component: String,
        text: String,
    },
    /// Set the layer of a component; no layer removes it.
    SetLayer {
        component: String,
        layer: Option<String>,
    },
    /// Set the lifecycle of a component (`planned`); no lifecycle means built.
    SetLifecycle {
        component: String,
        lifecycle: Option<String>,
    },
    /// Replace the grant to the provider that `grant.component` names.
    SetGrant {
        component: String,
        grant: Value,
    },
    RemoveGrant {
        component: String,
        provider: String,
    },
    RemoveInterface {
        component: String,
        id: String,
    },
    /// Replace the operation of the interface that has the name of `operation`: its binding, typed
    /// inputs, output and errors.
    SetOperation {
        component: String,
        interface: String,
        operation: Value,
    },
    RemoveOperation {
        component: String,
        interface: String,
        name: String,
    },
    RemoveType {
        component: String,
        name: String,
    },
    SetLayout {
        positions: Vec<Place>,
    },
}

pub(super) fn list<'a>(
    document: &'a mut Value,
    key: &str,
) -> Result<&'a mut Vec<Value>, WriteError> {
    let object = document
        .as_object_mut()
        .ok_or_else(|| WriteError::Invalid("a node is an object".to_owned()))?;
    object
        .entry(key)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| WriteError::Invalid(format!("{key} is not a list")))
}

const OPTIONAL_LISTS: [&str; 4] = [
    "provides",
    "types",
    "requires",
    "forbidden_responsibilities",
];

/// The interface of the component with this id.
fn interface_of<'a>(
    document: &'a mut Value,
    component: &str,
    interface: &str,
) -> Result<&'a mut Value, WriteError> {
    list(document, "provides")?
        .iter_mut()
        .find(|item| item["id"] == interface)
        .ok_or_else(|| WriteError::Invalid(format!("{component:?} has no interface {interface:?}")))
}

/// Remove the one item of a list that `matches`; a list that holds no such item is refused.
fn remove_from(
    document: &mut Value,
    key: &str,
    component: &str,
    matches: impl Fn(&Value) -> bool,
) -> Result<(), WriteError> {
    let items = list(document, key)?;
    let before = items.len();
    items.retain(|item| !matches(item));
    if items.len() == before {
        return Err(WriteError::Invalid(format!(
            "{component:?} has no such entry in {key}"
        )));
    }
    // An optional list that becomes empty leaves the document. A required list stays, so that the
    // typed reader refuses an interface with no operation.
    if items.is_empty() && OPTIONAL_LISTS.contains(&key) {
        if let Some(object) = document.as_object_mut() {
            object.remove(key);
        }
    }
    Ok(())
}

fn set_or_remove(document: &mut Value, key: &str, value: Option<String>) {
    if let Some(object) = document.as_object_mut() {
        match value {
            Some(text) => object.insert(key.to_owned(), json!(text)),
            None => object.remove(key),
        };
    }
}

impl Edit {
    /// The component that this edit changes inside its own file; `None` for an edit of another kind.
    pub(super) fn component(&self) -> Option<&str> {
        match self {
            Edit::AddResponsibility { component, .. }
            | Edit::RemoveResponsibility { component, .. }
            | Edit::AddInterface { component, .. }
            | Edit::AddOperation { component, .. }
            | Edit::AddType { component, .. }
            | Edit::AddGrant { component, .. }
            | Edit::AddForbiddenResponsibility { component, .. }
            | Edit::RemoveForbiddenResponsibility { component, .. }
            | Edit::SetLayer { component, .. }
            | Edit::SetLifecycle { component, .. }
            | Edit::SetGrant { component, .. }
            | Edit::RemoveGrant { component, .. }
            | Edit::RemoveInterface { component, .. }
            | Edit::RemoveOperation { component, .. }
            | Edit::SetOperation { component, .. }
            | Edit::RemoveType { component, .. } => Some(component),
            Edit::InitContract { .. } | Edit::AddComponent { .. } | Edit::SetLayout { .. } => None,
        }
    }

    /// Change the document of the component. The typed reader checks the result afterwards.
    pub(super) fn apply(self, document: &mut Value) -> Result<(), WriteError> {
        match self {
            Edit::AddResponsibility { text, .. } => {
                list(document, "responsibilities")?.push(json!(text))
            }
            Edit::RemoveResponsibility { component, text } => {
                let found = json!(text);
                remove_from(document, "responsibilities", &component, |i| i == &found)?
            }
            Edit::AddInterface { id, operation, .. } => {
                list(document, "provides")?.push(json!({"id": id, "operations": [operation]}));
            }
            Edit::AddOperation {
                component,
                interface,
                operation,
            } => {
                let found = interface_of(document, &component, &interface)?;
                list(found, "operations")?.push(operation);
            }
            Edit::AddType { data_type, .. } => list(document, "types")?.push(data_type),
            Edit::AddGrant { grant, .. } => list(document, "requires")?.push(grant),
            Edit::AddForbiddenResponsibility { text, .. } => {
                list(document, "forbidden_responsibilities")?.push(json!(text))
            }
            Edit::RemoveForbiddenResponsibility { component, text } => {
                let found = json!(text);
                remove_from(document, "forbidden_responsibilities", &component, |i| {
                    i == &found
                })?
            }
            Edit::SetLayer { layer, .. } => set_or_remove(document, "layer", layer),
            Edit::SetLifecycle { lifecycle, .. } => set_or_remove(document, "lifecycle", lifecycle),
            Edit::SetGrant { component, grant } => {
                let provider = grant["component"].clone();
                let items = list(document, "requires")?;
                let Some(at) = items.iter().position(|item| item["component"] == provider) else {
                    return Err(WriteError::Invalid(format!(
                        "{component:?} has no dependency on {provider}"
                    )));
                };
                items[at] = grant;
            }
            Edit::RemoveGrant {
                component,
                provider,
            } => remove_from(document, "requires", &component, |i| {
                i["component"] == provider
            })?,
            Edit::RemoveInterface { component, id } => {
                remove_from(document, "provides", &component, |i| i["id"] == id)?
            }
            Edit::SetOperation {
                component,
                interface,
                operation,
            } => {
                let found = interface_of(document, &component, &interface)?;
                let name = operation["name"].clone();
                let items = list(found, "operations")?;
                let Some(at) = items.iter().position(|item| item["name"] == name) else {
                    return Err(WriteError::Invalid(format!(
                        "{interface:?} has no operation {name}"
                    )));
                };
                items[at] = operation;
            }
            Edit::RemoveOperation {
                component,
                interface,
                name,
            } => {
                let found = interface_of(document, &component, &interface)?;
                remove_from(found, "operations", &component, |i| i["name"] == name)?
            }
            Edit::RemoveType { component, name } => {
                remove_from(document, "types", &component, |i| i["name"] == name)?
            }
            Edit::InitContract { .. } | Edit::AddComponent { .. } | Edit::SetLayout { .. } => {}
        }
        Ok(())
    }
}
