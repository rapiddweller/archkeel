// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The node grammar and the display policy for its keys.

use crate::error::Parsed;
use crate::json::{Json, Object};
use crate::model::Component;
use crate::model_declarations::Declarations;
use crate::read::fields;
use crate::rule::Rule;
use crate::scan_scope::ScanScope;
use crate::version::ContractVersion;

/// The schema of a directory contract file.
pub const NODE_SCHEMA: &str = "archkeel-contract-5";

/// The file name of a directory contract node.
pub const NODE_FILE: &str = ".archkeel.json";

// The directory schema includes every feature of the shared rule and declaration readers.
pub(crate) const NODE_FEATURES: ContractVersion = ContractVersion::V3_26;

/// One parsed node. Directory assembly checks its location and binds its references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub(crate) component: Component,
    pub(crate) rules: Vec<Rule>,
    pub(crate) declarations: Option<Declarations>,
}

impl Node {
    /// The component that this node declares.
    pub fn component(&self) -> &Component {
        &self.component
    }

    /// The scan settings that this node declares.
    pub fn scan(&self) -> Option<&ScanScope> {
        self.component.scan.as_ref()
    }

    /// Rules declared by a root node.
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Declarations made by a root node.
    pub fn declarations(&self) -> Option<&Declarations> {
        self.declarations.as_ref()
    }
}

/// An object in a directory contract whose fields the node grammar owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeObject {
    /// The node itself, including root-only fields.
    Node,
    /// One entry of `requires`.
    Requirement,
    /// The `scan` object.
    Scan,
}

/// How a grammar field appears in the Core display result.
#[derive(Clone, Copy)]
pub enum ProjectionStatus {
    /// The result shows the field or a summary of it.
    Projected,
    /// The result omits the field for this reason.
    NotProjected(&'static str),
}

#[derive(Clone, Copy)]
enum Presence {
    Required,
    Optional,
    RootOnly,
}

/// One accepted field and its display policy.
pub struct NodeField {
    /// The object that owns the field.
    pub object: NodeObject,
    /// The key in the node document.
    pub name: &'static str,
    /// The display policy. The Core preservation test requires a decision for each key.
    pub projection: Option<ProjectionStatus>,
    presence: Presence,
}

impl NodeField {
    const fn new(
        object: NodeObject,
        presence: Presence,
        name: &'static str,
        projection: Option<ProjectionStatus>,
    ) -> Self {
        Self {
            object,
            name,
            projection,
            presence,
        }
    }
}

use NodeObject::{Node as AtNode, Requirement, Scan};
use Presence::{Optional, Required, RootOnly};
use ProjectionStatus::{NotProjected, Projected};

/// The accepted node keys, including requirement and scan fields.
pub const NODE_FIELDS: &[NodeField] = &[
    NodeField::new(
        AtNode,
        Required,
        "schema",
        Some(NotProjected(
            "The reader checks the schema marker at input.",
        )),
    ),
    NodeField::new(AtNode, Required, "id", Some(Projected)),
    NodeField::new(AtNode, Required, "responsibilities", Some(Projected)),
    NodeField::new(
        AtNode,
        Required,
        "forbidden_responsibilities",
        Some(Projected),
    ),
    NodeField::new(AtNode, Optional, "layer", Some(Projected)),
    NodeField::new(AtNode, Optional, "public", Some(Projected)),
    NodeField::new(AtNode, Optional, "planned", Some(Projected)),
    NodeField::new(AtNode, Optional, "requires", Some(Projected)),
    NodeField::new(AtNode, Optional, "scan", Some(Projected)),
    NodeField::new(AtNode, Optional, "decided_by", Some(Projected)),
    NodeField::new(AtNode, RootOnly, "rules", Some(Projected)),
    NodeField::new(AtNode, RootOnly, "declarations", Some(Projected)),
    NodeField::new(Requirement, Required, "component", Some(Projected)),
    NodeField::new(Requirement, Required, "rationale", Some(Projected)),
    NodeField::new(Requirement, Optional, "through", Some(Projected)),
    NodeField::new(Requirement, Optional, "decided_by", Some(Projected)),
    NodeField::new(Scan, Required, "language", Some(Projected)),
    NodeField::new(Scan, Required, "roots", Some(Projected)),
    NodeField::new(Scan, Required, "namespace", Some(Projected)),
    NodeField::new(Scan, Optional, "tsconfig", Some(Projected)),
];

pub(crate) fn node_fields<'a>(
    raw: &'a Json,
    object: NodeObject,
    root: bool,
    label: &str,
) -> Parsed<&'a Object> {
    let mut required = Vec::new();
    let mut optional = Vec::new();
    for field in NODE_FIELDS.iter().filter(|field| field.object == object) {
        match field.presence {
            Required => required.push(field.name),
            Optional => optional.push(field.name),
            RootOnly if root => optional.push(field.name),
            RootOnly => {}
        }
    }
    fields(raw, &required, &optional, label)
}
