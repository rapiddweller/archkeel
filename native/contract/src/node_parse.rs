// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read a directory contract node with the shared field readers.

use crate::component::{optional_decided_by, public_entries, requires};
use crate::contract::parse_rules;
use crate::declarations::{declarations_object, finish, later_records};
use crate::error::{invalid, ErrorKind, ParseError};
use crate::json::{field, read, Json, Object};
use crate::model::{Component, ComponentLabel, ItemId, Lifecycle};
use crate::names::component_slug;
use crate::node::{
    node_fields, FieldPresence, Node, NodeObject, NodePresence, RequirementPresence, NODE_FEATURES,
    NODE_SCHEMA,
};
use crate::read::{given, nonempty_field, object, optional_nonempty, strings_field};
use crate::scan_scope::parse_scan_scope;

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
    let item = node_fields(&raw, NodeObject::Node, root, LABEL)?;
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
        scan: given(item, "scan")
            .map(|raw| parse_scan_scope(node_fields(raw, NodeObject::Scan, false, "scan")?))
            .transpose()?,
    };
    let rules = match field(item, "rules") {
        Some(Json::Array(rules)) => parse_rules(NODE_FEATURES, rules)?,
        Some(_) => return Err(invalid("node.rules must be an array")),
        None => Vec::new(),
    };
    let declaration_fields = given(item, "declarations")
        .map(declarations_object)
        .transpose()?;
    let declarations = declaration_fields
        .map(|object| finish(object, later_records(object, NODE_FEATURES)?))
        .transpose()?;
    let uml_presence = declaration_fields
        .and_then(|object| field(object, "uml"))
        .map(crate::node_uml::read)
        .transpose()?;
    Ok(Node {
        component,
        rules,
        declarations,
        presence: presence(item)?,
        uml_presence,
    })
}

pub(crate) fn field_presence(item: &Object, name: &str) -> FieldPresence {
    match field(item, name) {
        None => FieldPresence::Missing,
        Some(Json::Null) => FieldPresence::Null,
        Some(_) => FieldPresence::Value,
    }
}

fn presence(item: &Object) -> Result<NodePresence, ParseError> {
    let requirements = match field(item, "requires") {
        Some(Json::Array(items)) => items
            .iter()
            .map(|value| {
                let entry = object(value, "requirement")?;
                Ok(RequirementPresence {
                    through: field_presence(entry, "through"),
                    decided_by: field_presence(entry, "decided_by"),
                })
            })
            .collect::<Result<Vec<_>, ParseError>>()?,
        _ => Vec::new(),
    };
    let scan_tsconfig = match field(item, "scan") {
        Some(Json::Object(scan)) => field_presence(scan, "tsconfig"),
        _ => FieldPresence::Missing,
    };
    Ok(NodePresence {
        layer: field_presence(item, "layer"),
        public: field_presence(item, "public"),
        planned: field_presence(item, "planned"),
        requires: field_presence(item, "requires"),
        scan: field_presence(item, "scan"),
        scan_tsconfig,
        decided_by: field_presence(item, "decided_by"),
        rules: field_presence(item, "rules"),
        declarations: field_presence(item, "declarations"),
        requirements,
    })
}
