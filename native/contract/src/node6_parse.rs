// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The entry of the marker-6 reader: contract bytes in, a typed node out. The reader reads marker
//! `archkeel-contract-6` and nothing else; a node of another marker is refused as a wrong generation.

use crate::error::{invalid, ErrorKind, ParseError};
use crate::json::{field, read, Json};
use crate::node6::{ChildNode, DataType, Interface, LayoutFile, Operation, RootNode, TypeExpr};

/// The marker of a marker-6 node.
pub const NODE6_SCHEMA: &str = "archkeel-contract-6";

/// The marker of a layout file.
pub(crate) const LAYOUT6_SCHEMA: &str = "archkeel-layout-1";

/// One parsed node: the root of the repository or a node below it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Node6 {
    /// The `.archkeel.json` at the repository root: it adds the measuring area and the rules.
    Root(Box<RootNode>),
    /// Any other `.archkeel.json`.
    Child(Box<ChildNode>),
}

/// The marker check, apart from the grammar: a wrong marker is a `Version` error.
fn marker(bytes: &[u8], expected: &str) -> Result<(), ParseError> {
    match read(bytes)? {
        Json::Object(object) => match field(&object, "schema") {
            Some(Json::Text(found)) if found == expected => Ok(()),
            _ => Err(ParseError {
                kind: ErrorKind::Version,
                message: format!(
                    "contract generation is not supported; expected schema {expected:?}"
                ),
            }),
        },
        _ => Err(invalid("node must be an object")),
    }
}

fn methods(data: &DataType) -> &[Operation] {
    match data {
        DataType::Record { methods, .. }
        | DataType::Enumeration { methods, .. }
        | DataType::Opaque { methods, .. } => {
            methods.as_ref().map_or(&[], |list| list.0.as_slice())
        }
    }
}

/// SM7, the one semantic rule that needs one operation only: a failure is raised (`errors`) or
/// returned (`result`), never both. The rules that need the whole tree are checked at assembly (S2a, S3).
fn local_semantics(provides: &[Interface], types: &[DataType]) -> Result<(), ParseError> {
    let own = provides
        .iter()
        .flat_map(|interface| interface.operations.0.iter());
    for operation in own.chain(types.iter().flat_map(methods)) {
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

/// Parse a node. Only directory assembly knows whether it is the root.
pub(crate) fn parse_node6(bytes: &[u8], root: bool) -> Result<Node6, ParseError> {
    marker(bytes, NODE6_SCHEMA)?;
    if root {
        let node = serde_json::from_slice::<RootNode>(bytes)
            .map_err(|error| invalid(error.to_string()))?;
        local_semantics(
            node.provides.as_deref().unwrap_or_default(),
            node.types.as_deref().unwrap_or_default(),
        )?;
        Ok(Node6::Root(Box::new(node)))
    } else {
        let node = serde_json::from_slice::<ChildNode>(bytes)
            .map_err(|error| invalid(error.to_string()))?;
        local_semantics(
            node.provides.as_deref().unwrap_or_default(),
            node.types.as_deref().unwrap_or_default(),
        )?;
        Ok(Node6::Child(Box::new(node)))
    }
}

/// Parse a layout file: positions only, no relation.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "S4, the contract writer, reads the layout files")
)]
pub(crate) fn parse_layout6(bytes: &[u8]) -> Result<LayoutFile, ParseError> {
    marker(bytes, LAYOUT6_SCHEMA)?;
    serde_json::from_slice::<LayoutFile>(bytes).map_err(|error| invalid(error.to_string()))
}
