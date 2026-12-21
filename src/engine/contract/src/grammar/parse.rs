// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The entry of the marker-6 reader: contract bytes in, a typed node out. The reader reads marker
//! `archkeel-contract-6` and nothing else; a node of another marker is refused as a wrong generation.

use crate::error::{invalid, ErrorKind, ParseError};
use crate::grammar::names::{ItemBinding, Slug};
use crate::grammar::node::{ChildNode, DataType, Interface, Operation, RootNode, TypeExpr};
use crate::json::{field, read, Json};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The marker of a marker-6 node.
pub const NODE_SCHEMA: &str = "archkeel-contract-6";

/// The marker of a layout file.
pub(crate) const LAYOUT_SCHEMA: &str = "archkeel-layout-1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub(crate) enum LayoutMarker {
    #[serde(rename = "archkeel-layout-1")]
    V1,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Position {
    pub(crate) id: Slug,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

/// Layout only, in its own file `.archkeel.layout.json` beside the node: outside the revision digest of the contract.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LayoutFile {
    pub(crate) schema: LayoutMarker,
    pub(crate) positions: Vec<Position>,
}

/// One parsed node: the root of the repository or a node below it.
#[derive(Clone, Debug, PartialEq, ::serde::Serialize)]
#[serde(untagged)]
pub(crate) enum NodeDocument {
    /// The `.archkeel.json` at the repository root: it adds the measuring area and the rules.
    Root(Box<RootNode>),
    /// Any other `.archkeel.json`.
    Child(Box<ChildNode>),
}

/// The marker check, apart from the grammar: a wrong marker is a `Version` error that names what the file holds.
fn marker(bytes: &[u8], expected: &str) -> Result<(), ParseError> {
    let Json::Object(object) = read(bytes)? else {
        return Err(invalid("node must be an object"));
    };
    let found = match field(&object, "schema") {
        Some(Json::Text(found)) if found == expected => return Ok(()),
        Some(Json::Text(found)) => format!("the contract generation {found:?} was removed in 5.0"),
        _ if field(&object, "schema_version").is_some() => {
            "the flat contract format (`schema_version`) was removed in 5.0".to_owned()
        }
        _ => "the file has no `schema` marker".to_owned(),
    };
    Err(ParseError {
        kind: ErrorKind::Version,
        message: format!(
            "RETIRED FORMAT: {found}; only schema {expected:?} is read. A 4.x node is not converted: 5.0 uses a new contract format and refuses it. Write the node by hand with this schema"
        ),
    })
}

/// SM7, the one semantic rule that needs one operation only: a failure is raised (`errors`) or
/// returned (`result`), never both. The rules that need the whole tree are checked at assembly (S2a, S3).
fn local_semantics(provides: &[Interface], types: &[DataType]) -> Result<(), ParseError> {
    let own = provides
        .iter()
        .flat_map(|interface| interface.operations.0.iter());
    for operation in own.chain(types.iter().flat_map(DataType::methods)) {
        let returns_result = operation
            .signature
            .as_ref()
            .is_some_and(|signature| matches!(signature.returns, TypeExpr::Result(_)));
        if returns_result && operation.errors.is_some() {
            return Err(invalid(format!(
                "SM7 operation {:?}: `errors` and a `result` return type state the failure twice",
                String::from(operation.name.clone())
            )));
        }
    }
    Ok(())
}

/// serde reads a struct from an array as well, by position. A record of the grammar is an object: where the typed
/// document has a record and the input has something else, the input is refused. The typed document serializes
/// every record as an object, so one comparison covers every depth.
fn objects_only(
    input: &serde_json::Value,
    typed: &serde_json::Value,
    at: &str,
) -> Result<(), ParseError> {
    use serde_json::Value;
    match (input, typed) {
        (Value::Object(given), Value::Object(read)) => read
            .iter()
            .filter_map(|(key, value)| given.get(key).map(|given| (key, given, value)))
            .try_for_each(|(key, given, value)| objects_only(given, value, &format!("{at}.{key}"))),
        (_, Value::Object(_)) => Err(invalid(format!("{at} must be an object"))),
        (Value::Array(given), Value::Array(read)) => given
            .iter()
            .zip(read)
            .enumerate()
            .try_for_each(|(index, (given, value))| {
                objects_only(given, value, &format!("{at}[{index}]"))
            }),
        _ => Ok(()),
    }
}

fn read_objects<T: serde::de::DeserializeOwned + serde::Serialize>(
    bytes: &[u8],
) -> Result<T, ParseError> {
    let node = serde_json::from_slice::<T>(bytes).map_err(|error| invalid(error.to_string()))?;
    let input: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
    let typed = serde_json::to_value(&node).map_err(|error| invalid(error.to_string()))?;
    objects_only(&input, &typed, "node")?;
    Ok(node)
}

/// Parse a node. Only directory assembly knows whether it is the root.
pub(crate) fn parse_node_document(bytes: &[u8], root: bool) -> Result<NodeDocument, ParseError> {
    marker(bytes, NODE_SCHEMA)?;
    if root {
        let node = read_objects::<RootNode>(bytes)?;
        local_semantics(
            node.provides.as_deref().unwrap_or_default(),
            node.types.as_deref().unwrap_or_default(),
        )?;
        Ok(NodeDocument::Root(Box::new(node)))
    } else {
        let node = read_objects::<ChildNode>(bytes)?;
        local_semantics(
            node.provides.as_deref().unwrap_or_default(),
            node.types.as_deref().unwrap_or_default(),
        )?;
        Ok(NodeDocument::Child(Box::new(node)))
    }
}

/// Parse a layout file: positions only, no relation.
pub(crate) fn parse_layout_document(bytes: &[u8]) -> Result<LayoutFile, ParseError> {
    marker(bytes, LAYOUT_SCHEMA)?;
    read_objects::<LayoutFile>(bytes)
}

impl DataType {
    /// The name of the type.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::External { name, .. }
            | Self::Alias { name, .. }
            | Self::Record { name, .. }
            | Self::Enumeration { name, .. }
            | Self::Opaque { name, .. } => name.as_str(),
        }
    }

    pub(crate) fn is_planned(&self) -> bool {
        match self {
            Self::External { .. } | Self::Alias { .. } => false,
            Self::Record { lifecycle, .. }
            | Self::Enumeration { lifecycle, .. }
            | Self::Opaque { lifecycle, .. } => lifecycle.is_some(),
        }
    }

    /// The binding this component owns. An external reference is not a binding.
    pub(crate) fn binding(&self) -> Option<&ItemBinding> {
        match self {
            Self::External { .. } => None,
            Self::Alias { binding, .. } => Some(binding),
            Self::Record { binding, .. }
            | Self::Enumeration { binding, .. }
            | Self::Opaque { binding, .. } => binding.as_ref(),
        }
    }

    /// The methods of the type: the operation model again.
    pub(crate) fn methods(&self) -> &[Operation] {
        match self {
            Self::External { .. } | Self::Alias { .. } => &[],
            Self::Record { methods, .. }
            | Self::Enumeration { methods, .. }
            | Self::Opaque { methods, .. } => {
                methods.as_ref().map_or(&[], |list| list.0.as_slice())
            }
        }
    }
}
