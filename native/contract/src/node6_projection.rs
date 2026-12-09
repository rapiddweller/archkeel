// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one typed projection of a validated marker-6 node into the `Component` that Model and Eval read (AD-3405). It
//! is not a second model: the marker-6 documents stay the one source, and this file carries the fields that the
//! rules read. A field that the projection drops is listed in `FIELDS` and held: a verdict must not rest on it.
//! The permission of a type-only grant is expressed as the bindings of the provider's types; a grant that reaches
//! no item with a binding is dropped, so it permits nothing.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{invalid, ParseError};
use crate::macros::{wrap_all, Wrap};
use crate::model::{
    Component, ComponentLabel, DecidedBy, ItemId, Lifecycle, Requirement, Selector,
};
use crate::model_declarations::Declarations;
use crate::node6::{self, DataType, Grant, Interface};
use crate::node6_parse::Node6;
use crate::node6_semantic::parts_view::{parts, Parts};
use crate::rule::Rule;
use crate::scan_scope::ScanScope;

/// What the projection does with one field of the marker-6 types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// The Eval projection carries the field.
    Projected,
    /// The projection drops the field and no check reads it yet: the contract names a hold with this capability.
    Held(&'static str),
}

/// The capability of the declared signature holds. A `signature_conformity` rule retires it for the run.
pub const SIGNATURE_CAPABILITY: &str = "S8 signature conformity";
const SIGNATURE: Fate = Fate::Held(SIGNATURE_CAPABILITY);
const MEMBER: Fate = Fate::Held("S8 member conformity");
/// The capability of a planned item that the projection cannot list (it has no binding) and of a grant lifecycle.
pub(crate) const LIFECYCLE_CAPABILITY: &str = "S6 lifecycle";
const LIFECYCLE: Fate = Fate::Held(LIFECYCLE_CAPABILITY);
const LAYOUT: Fate = Fate::Held("S4 layout");

/// The fate of every field of the marker-6 types, keyed `Type.field` as in the generated schema. One
/// table: a hold is derived from it, and a test fails when a field of the types has no entry here.
pub(crate) const FIELDS: &[(&str, Fate)] = &[
    ("ChildNode.constants", Fate::Projected),
    ("ChildNode.decided_by", Fate::Projected),
    ("ChildNode.forbidden_responsibilities", Fate::Projected),
    ("ChildNode.id", Fate::Projected),
    ("ChildNode.layer", Fate::Projected),
    ("ChildNode.lifecycle", Fate::Projected),
    ("ChildNode.modules", Fate::Projected),
    ("ChildNode.provides", Fate::Projected),
    ("ChildNode.requires", Fate::Projected),
    ("ChildNode.responsibilities", Fate::Projected),
    ("ChildNode.scan", Fate::Projected),
    ("ChildNode.schema", Fate::Projected),
    ("ChildNode.types", Fate::Projected),
    ("ChildScan.language", Fate::Projected),
    ("ChildScan.namespace", Fate::Projected),
    ("ChildScan.roots", Fate::Projected),
    ("ChildScan.tsconfig", Fate::Projected),
    ("RootNode.constants", Fate::Projected),
    ("RootNode.decided_by", Fate::Projected),
    ("RootNode.declarations", Fate::Projected),
    ("RootNode.forbidden_responsibilities", Fate::Projected),
    ("RootNode.id", Fate::Projected),
    ("RootNode.layer", Fate::Projected),
    ("RootNode.lifecycle", Fate::Projected),
    ("RootNode.modules", Fate::Projected),
    ("RootNode.provides", Fate::Projected),
    ("RootNode.requires", Fate::Projected),
    ("RootNode.responsibilities", Fate::Projected),
    ("RootNode.rules", Fate::Projected),
    ("RootNode.scan", Fate::Projected),
    ("RootNode.schema", Fate::Projected),
    ("RootNode.types", Fate::Projected),
    ("Interface.id", Fate::Projected),
    ("Interface.operations", Fate::Projected),
    ("Operation.name", Fate::Projected),
    ("Operation.binding", Fate::Projected),
    ("Operation.lifecycle", Fate::Projected),
    ("Operation.async", SIGNATURE),
    ("Operation.signature", SIGNATURE),
    ("Operation.errors", SIGNATURE),
    ("Signature.parameters", SIGNATURE),
    ("Signature.returns", SIGNATURE),
    ("Parameter.name", SIGNATURE),
    ("Parameter.omittable", SIGNATURE),
    ("Parameter.type", SIGNATURE),
    ("Optional.optional", SIGNATURE),
    ("List.list", SIGNATURE),
    ("Map_.map", SIGNATURE),
    ("ResultOf.result", SIGNATURE),
    ("Tuple.tuple", SIGNATURE),
    ("DataType.binding", Fate::Projected),
    // `DataType.kind` carries the normative `opaque` member-access rule (SM15), which Eval does not check yet.
    ("DataType.kind", MEMBER),
    ("DataType.lifecycle", Fate::Projected),
    ("DataType.name", Fate::Projected),
    ("DataType.fields", MEMBER),
    ("DataType.values", MEMBER),
    ("DataType.methods", MEMBER),
    ("Field.name", MEMBER),
    ("Field.omittable", MEMBER),
    ("Field.type", MEMBER),
    ("Variant.fields", MEMBER),
    ("Variant.name", MEMBER),
    ("Constant.binding", Fate::Projected),
    ("Constant.lifecycle", Fate::Projected),
    ("Constant.name", Fate::Projected),
    ("Constant.type", Fate::Held("S8 constant type")),
    ("Grant.component", Fate::Projected),
    ("Grant.decided_by", Fate::Projected),
    ("Grant.lifecycle", LIFECYCLE),
    ("Grant.modules", Fate::Projected),
    ("Grant.obligation", Fate::Held("X9 obligation")),
    ("Grant.rationale", Fate::Projected),
    ("Grant.through", Fate::Projected),
    ("Grant.uses", MEMBER),
    ("Use.members", MEMBER),
    ("Use.type", MEMBER),
    // Read by the node walk of the tree reader (directory_tree.rs), which skips the directories; no rule reads it.
    ("Scan.exclude", Fate::Projected),
    ("Scan.language", Fate::Projected),
    ("Scan.namespace", Fate::Projected),
    ("Scan.roots", Fate::Projected),
    ("Scan.tsconfig", Fate::Projected),
    ("Position.id", LAYOUT),
    ("Position.x", LAYOUT),
    ("Position.y", LAYOUT),
    ("LayoutFile.positions", LAYOUT),
    ("LayoutFile.schema", LAYOUT),
];

/// The capability of a field that the projection drops, `None` for a projected field.
pub(crate) fn held(field: &str) -> Option<&'static str> {
    FIELDS
        .iter()
        .find(|(name, _)| *name == field)
        .and_then(|(_, fate)| match fate {
            Fate::Held(capability) => Some(*capability),
            Fate::Projected => None,
        })
}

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

/// What Model and Eval read of one validated marker-6 node: its component (grants not yet resolved), and, for the
/// root, its rules and declarations.
pub(crate) struct NodeRead {
    pub(crate) component: Component,
    pub(crate) rules: Vec<Rule>,
    pub(crate) declarations: Option<Declarations>,
}

/// The measuring area of a root `scan`: `language`, `roots` and `namespace` together, or none of them.
fn measuring_area(scan: &node6::Scan) -> Result<Option<ScanScope>, String> {
    match (&scan.language, &scan.roots, &scan.namespace) {
        (Some(language), Some(roots), Some(namespace)) => Ok(Some(ScanScope {
            language: language.as_str().to_owned(),
            roots: roots
                .0
                .iter()
                .map(|root| root.as_str().to_owned())
                .collect(),
            namespace: namespace.clone(),
            tsconfig: scan.tsconfig.as_ref().map(|path| path.as_str().to_owned()),
        })),
        (None, None, None) if scan.tsconfig.is_none() => Ok(None),
        _ => Err(
            "scan states `language`, `roots` and `namespace` together, or none of them".to_owned(),
        ),
    }
}

/// The measuring area of a child `scan`: all three scope fields are required by `ChildScan`.
fn child_measuring_area(scan: &node6::ChildScan) -> ScanScope {
    ScanScope {
        language: scan.language.as_str().to_owned(),
        roots: scan
            .roots
            .0
            .iter()
            .map(|root| root.as_str().to_owned())
            .collect(),
        namespace: scan.namespace.clone(),
        tsconfig: scan.tsconfig.as_ref().map(|path| path.as_str().to_owned()),
    }
}

/// The component of a validated marker-6 node, with the grants not yet resolved: Model and Eval read the
/// grants only after `grants` has rewritten them against the providers.
pub(crate) fn project(node: &Node6) -> Result<NodeRead, ParseError> {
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
        exact_modules: Vec::new(),
        responsibilities: p
            .responsibilities
            .iter()
            .map(|text| (*text).to_owned())
            .collect(),
        forbidden_responsibilities: p.forbidden.iter().map(|text| (*text).to_owned()).collect(),
        requires: None,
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
            Node6::Root(root) => match root.scan.as_ref().map(measuring_area) {
                Some(Ok(area)) => area,
                Some(Err(message)) => return Err(invalid(message)),
                None => None,
            },
            Node6::Child(child) => child.scan.as_ref().map(child_measuring_area),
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
    Ok(NodeRead {
        component,
        rules,
        declarations,
    })
}

/// Separated selectors of one grant: explicit operation/module ports, declared `interface.operation`
/// names, and auto-granted provider type/constant bindings.
struct ProjectedGrant {
    through: Vec<String>,
    granted_operations: Vec<String>,
    type_bindings: Vec<String>,
}

/// The permission of one grant, separating explicitly granted operation bindings and module ports
/// (`through`) from declared operation names (`granted_operations`) and auto-granted provider
/// type/constant bindings (`type_bindings`). An operation without an explicit binding cannot be
/// selected. `check` has refused an operation that the provider does not declare (SM3), so only
/// the binding is judged here.
fn grant_selectors(
    grant: &Grant,
    provider: &Surface,
    who: &str,
) -> Result<ProjectedGrant, ParseError> {
    let mut through = Vec::new();
    let mut granted_operations = Vec::new();
    for entry in &grant.through.0 {
        let binding = provider
            .operations
            .get(entry.as_str())
            .and_then(Option::as_ref);
        let Some(binding) = binding else {
            return Err(invalid(format!(
                "SM14: {who} may call {:?}, which has no explicit binding",
                entry.as_str()
            )));
        };
        through.push(binding.clone());
        granted_operations.push(entry.as_str().to_owned());
    }
    through.extend(
        grant
            .modules
            .iter()
            .flat_map(|ports| ports.0.iter())
            .map(|port| port.as_str().to_owned()),
    );
    let mut seen_through = BTreeSet::new();
    through.retain(|item| seen_through.insert(item.clone()));

    let mut type_bindings: Vec<String> = provider
        .named
        .iter()
        .filter(|name| name.contains(':'))
        .cloned()
        .collect();
    // Deduplicate provider type/constant bindings (e.g. a shared type and constant binding)
    // while keeping them strictly separate from explicitly granted operations in `through`.
    let mut seen_types = BTreeSet::new();
    type_bindings.retain(|item| seen_types.insert(item.clone()));

    Ok(ProjectedGrant {
        through,
        granted_operations,
        type_bindings,
    })
}

/// Rewrite the grants of every node against the surface of its providers. A grant that reaches no
/// selectable item (neither explicit port nor provider type binding) is dropped: it permits nothing.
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
        let projected = grant_selectors(grant, provider, p.id)?;
        if projected.through.is_empty() && projected.type_bindings.is_empty() {
            continue;
        }
        requires.push(Requirement {
            component: ComponentLabel::wrap(grant.component.as_str().to_owned()),
            rationale: grant.rationale.as_str().to_owned(),
            through: wrap_all(projected.through),
            granted_operations: projected.granted_operations,
            type_bindings: projected.type_bindings,
            decided_by: grant.decided_by.as_ref().map(|by| match by {
                node6::DecidedBy::Architect => DecidedBy::Architect,
                node6::DecidedBy::Agent => DecidedBy::Agent,
            }),
        });
    }
    Ok((!requires.is_empty()).then_some(requires))
}
