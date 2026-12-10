// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The common structural view of a parsed marker-6 root or child node, plus `DataType` accessors.

use crate::node6::{Constant, DataType, DecidedBy, Grant, Interface, Lifecycle, Operation};
use crate::node6_names::{ModulePath, Text};
use crate::node6_parse::Node6;

/// One node of the tree and the file that holds it.
pub(crate) struct Entry<'a> {
    /// The repository-relative file of the node.
    pub(crate) file: &'a str,
    /// The parsed node.
    pub(crate) node: &'a Node6,
}

/// The parts of a node that every node holds, root or not.
pub(crate) struct Parts<'a> {
    pub(crate) id: &'a str,
    pub(crate) responsibilities: Vec<&'a str>,
    pub(crate) forbidden: Vec<&'a str>,
    pub(crate) layer: Option<&'a str>,
    pub(crate) lifecycle: Option<&'a Lifecycle>,
    pub(crate) decided_by: Option<&'a DecidedBy>,
    pub(crate) modules: &'a [ModulePath],
    pub(crate) provides: &'a [Interface],
    pub(crate) types: &'a [DataType],
    pub(crate) constants: &'a [Constant],
    pub(crate) requires: &'a [Grant],
}

/// The common parts of a node.
pub(crate) fn parts(node: &Node6) -> Parts<'_> {
    macro_rules! of {
        ($n:expr) => {
            Parts {
                id: $n.id.as_str(),
                responsibilities: $n.responsibilities.0.iter().map(Text::as_str).collect(),
                forbidden: $n
                    .forbidden_responsibilities
                    .as_ref()
                    .map_or_else(Vec::new, |l| l.0.iter().map(Text::as_str).collect()),
                layer: $n.layer.as_ref().map(Text::as_str),
                lifecycle: $n.lifecycle.as_ref(),
                decided_by: $n.decided_by.as_ref(),
                modules: $n.modules.as_ref().map_or(&[], |m| m.0.as_slice()),
                provides: $n.provides.as_deref().unwrap_or_default(),
                types: $n.types.as_deref().unwrap_or_default(),
                constants: $n.constants.as_deref().unwrap_or_default(),
                requires: $n.requires.as_deref().unwrap_or_default(),
            }
        };
    }
    match node {
        Node6::Root(n) => of!(n),
        Node6::Child(n) => of!(n),
    }
}

impl DataType {
    /// The name of the type.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Record { name, .. }
            | Self::Enumeration { name, .. }
            | Self::Opaque { name, .. } => name.as_str(),
        }
    }

    pub(crate) fn is_planned(&self) -> bool {
        match self {
            Self::Record { lifecycle, .. }
            | Self::Enumeration { lifecycle, .. }
            | Self::Opaque { lifecycle, .. } => lifecycle.is_some(),
        }
    }

    pub(crate) fn is_bound(&self) -> bool {
        match self {
            Self::Record { binding, .. }
            | Self::Enumeration { binding, .. }
            | Self::Opaque { binding, .. } => binding.is_some(),
        }
    }

    /// The methods of the type: the operation model again.
    pub(crate) fn methods(&self) -> &[Operation] {
        match self {
            Self::Record { methods, .. }
            | Self::Enumeration { methods, .. }
            | Self::Opaque { methods, .. } => {
                methods.as_ref().map_or(&[], |list| list.0.as_slice())
            }
        }
    }
}
