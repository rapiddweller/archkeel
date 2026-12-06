// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The M0 bridge from a validated marker-6 node to the internal `Node` that Model and Eval already
//! read (AD-3405). It is not a second model: it carries the fields that the existing rules read and
//! drops the rest. Each dropped field has a slice that restores it, and the bridge is deleted when
//! those slices land.
//!
//! Dropped for M0 (restored by): `obligation` (S6, check X9); `omittable`, `async`, `errors`,
//! `signature`, the structure of types (`fields`, `values`, `methods`), `uses` and constants' types
//! (S8, member and signature conformity); `lifecycle` of an operation, type or grant (S6; a planned
//! item is listed as `planned`); `layer_order` reads `layer` and keeps it. The permission of a
//! type-only grant is expressed as the bindings of the provider's types; a grant that reaches no
//! item with a binding is dropped, so it permits nothing.

use std::collections::BTreeMap;

use crate::error::{invalid, ParseError};
use crate::macros::{wrap_all, Wrap};
use crate::model::{
    Component, ComponentLabel, DecidedBy, ItemId, Lifecycle, Requirement, Selector,
};
use crate::node::{FieldPresence, Node, NodePresence};
use crate::node6::{self, DataType, Grant, Interface};
use crate::node6_parse::Node6;
use crate::node6_semantic::{parts, Parts};
use crate::scan_scope::ScanScope;

/// What a provider offers, as the bindings that the existing rules read.
#[derive(Default)]
pub(crate) struct Surface {
    /// `interface.operation` to its explicit binding, when it has one.
    operations: BTreeMap<String, Option<String>>,
    /// The bindings of the types and constants, and the module ports.
    named: Vec<String>,
    /// The bindings of the planned items.
    planned: Vec<String>,
}

fn operations(interfaces: &[Interface], surface: &mut Surface) {
    for interface in interfaces {
        for operation in &interface.operations.0 {
            let key = format!("{}.{}", interface.id.as_str(), operation.name.as_str());
            let binding = operation.binding.as_ref().map(|b| b.as_str().to_owned());
            if operation.lifecycle.is_some() {
                surface.planned.extend(binding.clone());
            }
            surface.operations.insert(key, binding);
        }
    }
}

fn data_type(data: &DataType) -> (Option<&str>, bool) {
    let (binding, lifecycle) = match data {
        DataType::Record {
            binding, lifecycle, ..
        }
        | DataType::Enumeration {
            binding, lifecycle, ..
        }
        | DataType::Opaque {
            binding, lifecycle, ..
        } => (binding, lifecycle),
    };
    (binding.as_ref().map(|b| b.as_str()), lifecycle.is_some())
}

/// The surface of one node.
pub(crate) fn surface(parts: &Parts<'_>) -> Surface {
    let mut surface = Surface::default();
    operations(parts.provides, &mut surface);
    let types = parts.types.iter().map(data_type);
    let constants = parts.constants.iter().map(|c| {
        (
            c.binding.as_ref().map(|b| b.as_str()),
            c.lifecycle.is_some(),
        )
    });
    for (binding, planned) in types.chain(constants) {
        if let Some(binding) = binding {
            let list = if planned {
                &mut surface.planned
            } else {
                &mut surface.named
            };
            list.push(binding.to_owned());
        }
    }
    surface
        .named
        .extend(parts.modules.iter().map(|m| m.as_str().to_owned()));
    surface
}

fn present(surface: &Surface) -> Vec<String> {
    let mut all: Vec<String> = surface.operations.values().flatten().cloned().collect();
    all.extend(surface.named.iter().cloned());
    all
}

/// The `Node` of a validated marker-6 node, with the grants not yet resolved: Model and Eval read the
/// grants only after `grants` has rewritten them against the providers.
pub(crate) fn provisional(node: &Node6) -> Result<Node, ParseError> {
    let p = parts(node);
    let own = surface(&p);
    let planned_component = p.lifecycle.is_some();
    let mut public = present(&own);
    let mut planned = own.planned.clone();
    if planned_component {
        planned.append(&mut public);
    }
    let selectors = |list: Vec<String>| (!list.is_empty()).then(|| wrap_all::<Selector>(list));
    let component = Component {
        id: ItemId::wrap(p.id.to_owned()),
        label: ComponentLabel::wrap(p.id.to_owned()),
        packages: Vec::new(),
        exact_modules: Vec::new(),
        responsibilities: p
            .responsibilities
            .iter()
            .map(|text| (*text).to_owned())
            .collect(),
        forbidden_responsibilities: p.forbidden.iter().map(|text| (*text).to_owned()).collect(),
        provenance: Vec::new(),
        requires: None,
        inside: None,
        public: selectors(public),
        planned: selectors(planned),
        decided_by: p.decided_by.map(|by| match by {
            node6::DecidedBy::Architect => DecidedBy::Architect,
            node6::DecidedBy::Agent => DecidedBy::Agent,
        }),
        layer: p.layer.map(str::to_owned),
        lifecycle: planned_component.then_some(Lifecycle::Planned),
        path: None,
        scan: match node {
            Node6::Root(root) => root.scan.as_ref().map(|scan| ScanScope {
                language: scan.language.as_str().to_owned(),
                roots: scan
                    .roots
                    .0
                    .iter()
                    .map(|root| root.as_str().to_owned())
                    .collect(),
                namespace: scan.namespace.clone(),
                tsconfig: scan.tsconfig.as_ref().map(|path| path.as_str().to_owned()),
            }),
            Node6::Child(_) => None,
        },
    };
    let (rules, declarations) = match node {
        Node6::Root(root) => (
            root.rules
                .as_ref()
                .map(|rules| rules.0.clone())
                .unwrap_or_default(),
            root.declarations
                .as_ref()
                .map(|declarations| declarations.0.clone()),
        ),
        Node6::Child(_) => (Vec::new(), None),
    };
    Ok(Node {
        component,
        rules,
        declarations,
        presence: missing(),
        uml_presence: None,
    })
}

fn missing() -> NodePresence {
    let absent = FieldPresence::Missing;
    NodePresence {
        layer: absent,
        public: absent,
        planned: absent,
        requires: absent,
        scan: absent,
        scan_tsconfig: absent,
        decided_by: absent,
        rules: absent,
        declarations: absent,
        requirements: Vec::new(),
    }
}

/// The permission of one grant, as the selectors that the existing rules read: the bindings of the
/// listed operations, of the listed module ports and of every type of the provider (a grant lets the
/// consumer name the provider's types). An operation without an explicit binding cannot be selected
/// in M0; derivation is S7.
fn grant_selectors(
    grant: &Grant,
    provider: &Surface,
    who: &str,
) -> Result<Vec<String>, ParseError> {
    let mut selected = Vec::new();
    for entry in &grant.through.0 {
        match provider.operations.get(entry.as_str()) {
            Some(Some(binding)) => selected.push(binding.clone()),
            _ => {
                return Err(invalid(format!(
                    "SM14 (M0): {who} may call {:?}, which has no explicit binding; derivation is slice S7",
                    entry.as_str()
                )))
            }
        }
    }
    selected.extend(
        grant
            .modules
            .iter()
            .flat_map(|ports| ports.0.iter())
            .map(|port| port.as_str().to_owned()),
    );
    selected.extend(
        provider
            .named
            .iter()
            .filter(|name| name.contains(':'))
            .cloned(),
    );
    Ok(selected)
}

/// Rewrite the grants of every node against the surface of its providers. A grant that reaches no
/// selectable item is dropped: it permits nothing.
pub(crate) fn grants(
    node: &Node6,
    surfaces: &BTreeMap<String, Surface>,
) -> Result<Option<Vec<Requirement>>, ParseError> {
    let p = parts(node);
    let mut requires = Vec::new();
    for grant in p.requires {
        let provider = surfaces.get(grant.component.as_str()).ok_or_else(|| {
            invalid(format!(
                "component {:?} requires {:?}, which no node declares",
                p.id,
                grant.component.as_str()
            ))
        })?;
        let through = grant_selectors(grant, provider, p.id)?;
        if through.is_empty() {
            continue;
        }
        requires.push(Requirement {
            component: ComponentLabel::wrap(grant.component.as_str().to_owned()),
            rationale: grant.rationale.as_str().to_owned(),
            through: wrap_all(through),
            decided_by: grant.decided_by.as_ref().map(|by| match by {
                node6::DecidedBy::Architect => DecidedBy::Architect,
                node6::DecidedBy::Agent => DecidedBy::Agent,
            }),
        });
    }
    Ok((!requires.is_empty()).then_some(requires))
}
