// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Observations for the linked scalar export proof (AD-1730).

use std::collections::BTreeMap;

use crate::ids::FactId;

/// Observations that do not enter the normal symbol inventory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScalarEvidenceV1 {
    /// Literal assignments in the module bodies, including withheld modules.
    pub candidates: Vec<ScalarCandidate>,
    /// Import facts with a sole module-level binder. The flag says if the target is proven local.
    pub sole_imports: BTreeMap<FactId, bool>,
    /// Statements that the closed scan cannot show to be free of relevant effects.
    pub obstacles: Vec<(ScalarObstacle, String)>,
    /// Modules with a `__getattr__` binding and the location of that binding.
    pub module_getattr: BTreeMap<String, String>,
}

/// A written literal and its module binding evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScalarCandidate {
    /// The module that contains the assignment.
    pub module: String,
    /// The name on the left of the assignment.
    pub name: String,
    /// The exact literal form of the right side.
    pub kind: ScalarKind,
    /// The literal as written. Its precision does not depend on a Rust numeric type.
    pub literal: String,
    /// The source evidence of the assignment statement.
    pub site: String,
    /// Whether that statement is the only binder. Absent if there is no binding evidence.
    pub binding: Option<ScalarBinding>,
}

/// The literal forms that this proof reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarKind {
    /// A Python `str` literal.
    String,
    /// A Python `int` literal.
    Integer,
    /// A Python `float` literal.
    Float,
    /// A Python `bool` literal.
    Boolean,
    /// A Python `bytes` literal.
    Bytes,
}

/// What the binding walk observes for one literal assignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarBinding {
    /// The assignment is the one plain binder.
    Sole,
    /// Another statement or an open namespace can bind or delete the name.
    NotSole,
}

/// What stopped the closed scan. Each of these operations has unproved reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarObstacle {
    /// A statement that writes or deletes an attribute.
    AttributeWrite,
    /// A statement that writes or deletes a namespace entry.
    NamespaceWrite,
    /// A statement or an input that the closed scan cannot bound.
    OpaqueCode,
}
