// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The grammar of one directory contract file.

use crate::component::{optional_decided_by, public_entries, requires};
use crate::contract::parse_rules;
use crate::declarations::{declarations_object, finish, later_records};
use crate::error::{invalid, ErrorKind, ParseError};
use crate::json::{field, read, Json};
use crate::model::{Component, ComponentLabel, ItemId, Lifecycle};
use crate::model_declarations::Declarations;
use crate::names::component_slug;
use crate::read::{fields, given, nonempty_field, object, optional_nonempty, strings_field};
use crate::rule::Rule;
use crate::scan_scope::{parse_scan_scope, ScanScope};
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

/// Parse a directory contract file. Only directory assembly knows whether it is the root.
pub fn parse_node(bytes: &[u8]) -> Result<Node, ParseError> {
    parse_node_at(bytes, true)
}

/// Parse a node with the field set allowed at its location.
pub(crate) fn parse_node_at(bytes: &[u8], root: bool) -> Result<Node, ParseError> {
    const LABEL: &str = "node";
    let raw = read(bytes)?;
    let raw_fields = object(&raw, LABEL)?;
    if !matches!(field(raw_fields, "schema"), Some(Json::Text(schema)) if schema == NODE_SCHEMA) {
        return Err(ParseError {
            kind: ErrorKind::Version,
            message: format!(
                "contract generation is not supported; expected schema {NODE_SCHEMA:?}"
            ),
        });
    }
    let required = [
        "schema",
        "id",
        "responsibilities",
        "forbidden_responsibilities",
    ];
    let mut optional = vec![
        "layer",
        "public",
        "planned",
        "requires",
        "scan",
        "decided_by",
    ];
    if root {
        optional.extend(["rules", "declarations"]);
    }
    let item = fields(&raw, &required, &optional, LABEL)?;
    let id: String = nonempty_field(item, "id", LABEL)?;
    if !component_slug(&id) {
        return Err(invalid("node.id must be a lower-case component slug"));
    }
    let public = public_entries(item, "public", LABEL)?;
    let planned = public_entries(item, "planned", LABEL)?;
    let lifecycle = (planned.is_some() && public.as_ref().is_none_or(Vec::is_empty))
        .then_some(Lifecycle::Planned);
    let component = Component {
        id: ItemId(id.clone()),
        label: ComponentLabel(id),
        packages: Vec::new(),
        exact_modules: Vec::new(),
        responsibilities: strings_field(item, "responsibilities", LABEL, false)?,
        forbidden_responsibilities: strings_field(
            item,
            "forbidden_responsibilities",
            LABEL,
            false,
        )?,
        provenance: Vec::new(),
        requires: requires(item, LABEL)?,
        inside: None,
        public,
        planned,
        decided_by: optional_decided_by(item, LABEL)?,
        layer: optional_nonempty(item, "layer", LABEL)?,
        lifecycle,
        path: None,
        scan: given(item, "scan").map(parse_scan_scope).transpose()?,
    };
    let rules = match field(item, "rules") {
        Some(Json::Array(rules)) => parse_rules(NODE_FEATURES, rules)?,
        Some(_) => return Err(invalid("node.rules must be an array")),
        None => Vec::new(),
    };
    let declarations = given(item, "declarations")
        .map(|raw| {
            let object = declarations_object(raw)?;
            finish(object, later_records(object, NODE_FEATURES)?)
        })
        .transpose()?;
    Ok(Node {
        component,
        rules,
        declarations,
    })
}
