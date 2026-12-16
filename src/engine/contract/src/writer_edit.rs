//! The typed edits of the Contract Writer: the one grammar of the edit requests, and how each edit
//! changes the node document of its component. The typed reader checks the result afterwards.

use super::types::WriteError;
use crate::grammar::node::Use;
use crate::model::{DecidedBy, ItemId};
use crate::window_patterns::{ReviewScope, WindowClass, WindowKind, WindowPattern};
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
    /// Replace the member groups, or create a missing interface with just those groups.
    SetInterfaceMembers {
        component: String,
        interface: String,
        uses: Vec<Use>,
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
    /// Replace the type of the component that has the name of `data_type`.
    SetType {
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
    /// Record a proposal. A reviewer must supply a separate decision and review.
    AddWindowClass {
        id: ItemId,
        premise_id: ItemId,
        rationale: String,
        site: WindowClass,
    },
    /// Append one rule to the root contract's `rules` list; refuses a duplicate id or invalid rule.
    AddRule {
        rule: Value,
    },
    /// Replace the root contract rule whose `id` matches `rule.id`.
    SetRule {
        rule: Value,
    },
    /// Remove the root contract rule with this `id`.
    RemoveRule {
        id: String,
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

const OPTIONAL_LISTS: [&str; 5] = [
    "provides",
    "types",
    "requires",
    "forbidden_responsibilities",
    "rules",
];

/// The interface of the component with this id.
fn interface_of<'a>(
    document: &'a mut Value,
    component: &str,
    interface: &str,
) -> Result<&'a mut Value, WriteError> {
    find_interface(list(document, "provides")?, interface)
        .ok_or_else(|| missing_interface(component, interface))
}

fn find_interface<'a>(interfaces: &'a mut [Value], id: &str) -> Option<&'a mut Value> {
    interfaces.iter_mut().find(|item| item["id"] == id)
}

fn missing_interface(component: &str, interface: &str) -> WriteError {
    WriteError::Invalid(format!("{component:?} has no interface {interface:?}"))
}

fn set_interface_members(
    document: &mut Value,
    component: &str,
    interface: &str,
    uses: &[Use],
) -> Result<(), WriteError> {
    let interfaces = list(document, "provides")?;
    if let Some(found) = find_interface(interfaces, interface) {
        let fields = found
            .as_object_mut()
            .ok_or_else(|| WriteError::Invalid("an interface is an object".to_owned()))?;
        if uses.is_empty() {
            fields.remove("uses");
        } else {
            fields.insert("uses".to_owned(), json!(uses));
        }
    } else if uses.is_empty() {
        return Err(missing_interface(component, interface));
    } else {
        interfaces.push(json!({"id": interface, "operations": [], "uses": uses}));
    }
    Ok(())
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
    // Keep required lists so the reader can check the interface even after its last operation goes.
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

/// Replace the one item of `key` whose string `field` equals `replacement[field]`.
fn replace_by(
    document: &mut Value,
    key: &str,
    field: &str,
    owner: &str,
    replacement: Value,
) -> Result<(), WriteError> {
    let Some(expected) = replacement.get(field).and_then(Value::as_str) else {
        return Err(WriteError::Invalid(format!(
            "{key} entry must have a string {field}"
        )));
    };
    let items = list(document, key)?;
    let Some(at) = items
        .iter()
        .position(|item| item.get(field).and_then(Value::as_str) == Some(expected))
    else {
        return Err(WriteError::Invalid(format!(
            "{owner:?} has no {key} entry with {field} {expected:?}"
        )));
    };
    items[at] = replacement;
    Ok(())
}

impl Edit {
    /// The component that this edit changes inside its own file; `None` for an edit of another kind.
    pub(super) fn component(&self) -> Option<&str> {
        match self {
            Edit::AddResponsibility { component, .. }
            | Edit::RemoveResponsibility { component, .. }
            | Edit::AddInterface { component, .. }
            | Edit::SetInterfaceMembers { component, .. }
            | Edit::AddOperation { component, .. }
            | Edit::AddType { component, .. }
            | Edit::SetType { component, .. }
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
            Edit::InitContract { .. }
            | Edit::AddComponent { .. }
            | Edit::AddWindowClass { .. }
            | Edit::AddRule { .. }
            | Edit::SetRule { .. }
            | Edit::RemoveRule { .. }
            | Edit::SetLayout { .. } => None,
        }
    }

    /// True when this edit updates the root `.archkeel.json` document directly.
    pub(super) fn targets_root(&self) -> bool {
        matches!(
            self,
            Edit::AddWindowClass { .. }
                | Edit::AddRule { .. }
                | Edit::SetRule { .. }
                | Edit::RemoveRule { .. }
        )
    }

    /// Change the root document. The typed reader checks the whole tree afterwards.
    pub(super) fn apply_root(self, document: &mut Value) -> Result<(), WriteError> {
        match self {
            Edit::AddWindowClass {
                id,
                premise_id,
                rationale,
                site,
            } => {
                let mut pattern = WindowPattern {
                    id,
                    premise_id,
                    window_kind: WindowKind::PythonWriter,
                    site: ReviewScope::Class(site),
                    decided_by: DecidedBy::Agent,
                    authored_by: DecidedBy::Agent,
                    approved_by: String::new(),
                    rationale,
                    entry_digest: String::new(),
                };
                pattern.entry_digest = pattern
                    .digest()
                    .ok_or_else(|| WriteError::Invalid("cannot digest the proposal".to_owned()))?;
                if document.get("declarations").is_none() {
                    document["declarations"] = json!({});
                }
                list(&mut document["declarations"], "window_patterns")?.push(json!(pattern));
            }
            Edit::AddRule { rule } => {
                let Some(id) = rule.get("id").and_then(Value::as_str) else {
                    return Err(WriteError::Invalid("rule must have a string id".to_owned()));
                };
                let items = list(document, "rules")?;
                if items
                    .iter()
                    .any(|item| item.get("id").and_then(Value::as_str) == Some(id))
                {
                    return Err(WriteError::Invalid(format!(
                        "root contract already has rule {id:?}"
                    )));
                }
                items.push(rule);
            }
            Edit::SetRule { rule } => replace_by(document, "rules", "id", ".archkeel.json", rule)?,
            Edit::RemoveRule { id } => remove_from(document, "rules", ".archkeel.json", |item| {
                item.get("id").and_then(Value::as_str) == Some(id.as_str())
            })?,
            _ => return Err(WriteError::Invalid("an edit changes one file".to_owned())),
        }
        Ok(())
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
            Edit::SetInterfaceMembers {
                component,
                interface,
                uses,
            } => set_interface_members(document, &component, &interface, &uses)?,
            Edit::AddOperation {
                component,
                interface,
                operation,
            } => {
                let found = interface_of(document, &component, &interface)?;
                list(found, "operations")?.push(operation);
            }
            Edit::AddType { data_type, .. } => list(document, "types")?.push(data_type),
            Edit::SetType {
                component,
                data_type,
            } => replace_by(document, "types", "name", &component, data_type)?,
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
                replace_by(document, "requires", "component", &component, grant)?;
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
                replace_by(found, "operations", "name", &interface, operation)?;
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
            Edit::InitContract { .. }
            | Edit::AddComponent { .. }
            | Edit::AddWindowClass { .. }
            | Edit::AddRule { .. }
            | Edit::SetRule { .. }
            | Edit::RemoveRule { .. }
            | Edit::SetLayout { .. } => {}
        }
        Ok(())
    }
}
