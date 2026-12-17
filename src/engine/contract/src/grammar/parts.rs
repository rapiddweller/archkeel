// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The common structural view of a parsed marker-6 root or child node.

use crate::grammar::names::{ModulePath, SafePath, Text};
use crate::grammar::node::{Constant, DataType, DecidedBy, Grant, Interface, Lifecycle};
use crate::grammar::parse::NodeDocument;

/// One node of the tree and the file that holds it.
pub(crate) struct Entry<'a> {
    /// The repository-relative file of the node.
    pub(crate) file: &'a str,
    /// The parsed node.
    pub(crate) node: &'a NodeDocument,
}

/// The parts of a node that every node holds, root or not.
pub(crate) struct Parts<'a> {
    pub(crate) id: &'a str,
    pub(crate) responsibilities: &'a [Text],
    pub(crate) forbidden: &'a [Text],
    pub(crate) layer: Option<&'a Text>,
    pub(crate) lifecycle: Option<&'a Lifecycle>,
    pub(crate) decided_by: Option<&'a DecidedBy>,
    pub(crate) modules: &'a [ModulePath],
    pub(crate) owns: Option<&'a [SafePath]>,
    pub(crate) provides: &'a [Interface],
    pub(crate) types: &'a [DataType],
    pub(crate) constants: &'a [Constant],
    pub(crate) requires: &'a [Grant],
}

/// The common parts of a node.
pub(crate) fn parts(node: &NodeDocument) -> Parts<'_> {
    macro_rules! of {
        ($n:expr) => {
            Parts {
                id: $n.id.as_str(),
                responsibilities: &$n.responsibilities.0,
                forbidden: $n
                    .forbidden_responsibilities
                    .as_ref()
                    .map_or(&[], |list| list.0.as_slice()),
                layer: $n.layer.as_ref(),
                lifecycle: $n.lifecycle.as_ref(),
                decided_by: $n.decided_by.as_ref(),
                modules: $n.modules.as_ref().map_or(&[], |m| m.0.as_slice()),
                owns: $n.owns.as_ref().map(|paths| paths.0.as_slice()),
                provides: $n.provides.as_deref().unwrap_or_default(),
                types: $n.types.as_deref().unwrap_or_default(),
                constants: $n.constants.as_deref().unwrap_or_default(),
                requires: $n.requires.as_deref().unwrap_or_default(),
            }
        };
    }
    match node {
        NodeDocument::Root(n) => of!(n),
        NodeDocument::Child(n) => of!(n),
    }
}
