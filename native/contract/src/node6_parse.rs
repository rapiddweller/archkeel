// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The entry of the marker-6 reader: contract bytes in, a typed node out. The reader reads marker
//! `archkeel-contract-6` and nothing else; a node of another marker is refused as a wrong generation.

use crate::error::{invalid, ErrorKind, ParseError};
use crate::json::{field, read, Json};
use crate::node6::{ChildNode, LayoutFile, RootNode};

/// The marker of a marker-6 node.
pub(crate) const NODE6_SCHEMA: &str = "archkeel-contract-6";

/// The marker of a layout file.
pub(crate) const LAYOUT6_SCHEMA: &str = "archkeel-layout-1";

/// One parsed node: the root of the repository or a node below it.
#[derive(Clone, Debug, PartialEq)]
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

/// Parse a node. Only directory assembly knows whether it is the root.
pub(crate) fn parse_node6(bytes: &[u8], root: bool) -> Result<Node6, ParseError> {
    marker(bytes, NODE6_SCHEMA)?;
    if root {
        serde_json::from_slice::<RootNode>(bytes)
            .map(|node| Node6::Root(Box::new(node)))
            .map_err(|error| invalid(error.to_string()))
    } else {
        serde_json::from_slice::<ChildNode>(bytes)
            .map(|node| Node6::Child(Box::new(node)))
            .map_err(|error| invalid(error.to_string()))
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
