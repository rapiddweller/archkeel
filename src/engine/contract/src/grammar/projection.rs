// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one typed projection of a validated marker-6 node into the `Component` that Model and Eval read (AD-3405). It
//! is not a second model: the marker-6 documents stay the one source, and this file carries the fields that the
//! rules read. A field that the projection drops is listed in `FIELDS` and held: a verdict must not rest on it.
//! The permission of a type-only grant is expressed as the bindings of the provider's types; a grant that reaches
//! no item with a binding is dropped, so it permits nothing.

use crate::effect::ContractMode;
use crate::error::{invalid, ParseError};
use crate::grammar::declarations::{
    DeclaredConstant, DeclaredField, DeclaredTypeKind, DeclaredTypeSpec, DeclaredVariant,
};
pub(crate) use crate::grammar::grants::{grants, present, surface, Surface};
use crate::grammar::node::{self, Constant, DataType, EnumValue, Operation, TypeExpr};
use crate::grammar::parse::NodeDocument;
use crate::grammar::parts::{parts, Entry};
use crate::grammar::signatures::{DeclaredParameter, DeclaredSignature, DeclaredType, Owner};
use crate::macros::{wrap_all, Wrap};
use crate::model::{Component, ComponentLabel, DecidedBy, ItemId, Lifecycle, Selector};
use crate::model_declarations::Declarations;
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

/// The capability of signature holds. Eval retires only the projected active signatures.
pub const SIGNATURE_CAPABILITY: &str = "S8 signature conformity";
const SIGNATURE: Fate = Fate::Held(SIGNATURE_CAPABILITY);
const MEMBER: Fate = Fate::Held("S8 member conformity");
/// The lifecycle of a planned declaration needs separate evidence.
pub(crate) const LIFECYCLE_CAPABILITY: &str = "S6 lifecycle";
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
    ("ChildNode.owns", Fate::Projected),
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
    ("RootNode.contract_mode", Fate::Projected),
    ("RootNode.decided_by", Fate::Projected),
    ("RootNode.declarations", Fate::Projected),
    ("RootNode.forbidden_responsibilities", Fate::Projected),
    ("RootNode.id", Fate::Projected),
    ("RootNode.layer", Fate::Projected),
    ("RootNode.lifecycle", Fate::Projected),
    ("RootNode.modules", Fate::Projected),
    ("RootNode.owns", Fate::Projected),
    ("RootNode.provides", Fate::Projected),
    ("RootNode.requires", Fate::Projected),
    ("RootNode.responsibilities", Fate::Projected),
    ("RootNode.rules", Fate::Projected),
    ("RootNode.scan", Fate::Projected),
    ("RootNode.schema", Fate::Projected),
    ("RootNode.types", Fate::Projected),
    ("Interface.id", Fate::Projected),
    ("Interface.operations", Fate::Projected),
    ("Interface.uses", MEMBER),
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
    ("SetOf.set", SIGNATURE),
    ("Map_.map", SIGNATURE),
    ("ResultOf.result", SIGNATURE),
    ("Tuple.tuple", SIGNATURE),
    ("DataType.binding", Fate::Projected),
    ("DataType.reference", Fate::Projected),
    // `DataType.kind` carries the normative `opaque` member-access rule (SM15), which Eval does not check yet.
    ("DataType.kind", MEMBER),
    ("DataType.lifecycle", Fate::Projected),
    ("DataType.name", Fate::Projected),
    ("DataType.fields", MEMBER),
    ("DataType.projection", Fate::Projected),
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
    ("Grant.constants", Fate::Projected),
    ("Grant.decided_by", Fate::Projected),
    ("Grant.lifecycle", Fate::Projected),
    ("Grant.modules", Fate::Projected),
    ("Grant.obligation", Fate::Held("X9 obligation")),
    ("Grant.rationale", Fate::Projected),
    ("Grant.through", Fate::Projected),
    ("Grant.types", Fate::Projected),
    ("Grant.uses", MEMBER),
    ("Use.members", MEMBER),
    ("Use.projection", MEMBER),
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

/// What Model and Eval read of one validated marker-6 node: its component (grants not yet resolved), and, for the
/// root, its rules and declarations.
pub(crate) struct NodeRead {
    pub(crate) component: Component,
    pub(crate) contract_mode: Option<ContractMode>,
    pub(crate) rules: Vec<Rule>,
    pub(crate) declarations: Option<Declarations>,
}

/// The measuring area of a root `scan`: `language`, `roots` and `namespace` together, or none of them.
fn measuring_area(scan: &node::Scan) -> Result<Option<ScanScope>, String> {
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
fn child_measuring_area(scan: &node::ChildScan) -> ScanScope {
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

/// The active signatures in tree order. Planned signatures stay in the document and hold list.
pub(crate) fn declared_signatures(entries: &[Entry<'_>]) -> Vec<DeclaredSignature> {
    let mut found = Vec::new();
    for entry in entries {
        let node = parts(entry.node);
        if node.lifecycle.is_some() {
            continue;
        }
        for interface in node.provides {
            for operation in &interface.operations.0 {
                found.extend(of_operation(
                    node.id,
                    Owner::Interface(interface.id.as_str()),
                    operation,
                ));
            }
        }
        for data in node.types.iter().filter(|data| !data.is_planned()) {
            for method in data.methods() {
                found.extend(of_operation(node.id, Owner::Type(data.name()), method));
            }
        }
    }
    found
}

pub(crate) fn declared_types(entries: &[Entry<'_>]) -> Vec<DeclaredTypeSpec> {
    let mut found = Vec::new();
    for entry in entries {
        let node = parts(entry.node);
        for data in node.types {
            let mut spec = of_data_type(node.id, data);
            spec.lifecycle = spec.lifecycle.or_else(|| lifecycle(node.lifecycle));
            found.push(spec);
        }
    }
    found
}

pub(crate) fn declared_constants(entries: &[Entry<'_>]) -> Vec<DeclaredConstant> {
    let mut found = Vec::new();
    for entry in entries {
        let node = parts(entry.node);
        for constant in node.constants {
            let mut spec = of_constant(node.id, constant);
            spec.lifecycle = spec.lifecycle.or_else(|| lifecycle(node.lifecycle));
            found.push(spec);
        }
    }
    found
}

fn declared_type(expr: &TypeExpr) -> DeclaredType {
    let boxed = |inner: &TypeExpr| Box::new(declared_type(inner));
    match expr {
        TypeExpr::Name(name) => DeclaredType::Name(name.as_str().to_owned()),
        TypeExpr::Optional(inner) => DeclaredType::Optional(boxed(&inner.optional)),
        TypeExpr::List(inner) => DeclaredType::List(boxed(&inner.list)),
        TypeExpr::Set(inner) => DeclaredType::Set(boxed(&inner.set)),
        TypeExpr::Map(pair) => DeclaredType::Map(boxed(&pair.map.0), boxed(&pair.map.1)),
        TypeExpr::Result(pair) => {
            DeclaredType::Result(boxed(&pair.result.0), boxed(&pair.result.1))
        }
        TypeExpr::Tuple(tuple) => {
            DeclaredType::Tuple(tuple.tuple.0.iter().map(declared_type).collect())
        }
    }
}

fn of_operation(
    component: &str,
    owner: Owner<'_>,
    operation: &Operation,
) -> Option<DeclaredSignature> {
    if operation.lifecycle.is_some() {
        return None;
    }
    let signature = operation.signature.as_ref()?;
    let name = operation.name.as_str();
    let (Owner::Interface(place) | Owner::Type(place)) = owner;
    Some(DeclaredSignature {
        component: component.to_owned(),
        operation: format!("{place}.{name}"),
        declaration: owner.declaration(name),
        binding: operation.binding.as_ref().map(|b| b.as_str().to_owned()),
        parameters: signature
            .parameters
            .iter()
            .map(|parameter| DeclaredParameter {
                name: parameter.name.as_str().to_owned(),
                ty: declared_type(&parameter.ty),
                omittable: parameter.omittable == Some(true),
            })
            .collect(),
        returns: declared_type(&signature.returns),
        is_async: operation.is_async == Some(true),
        errors: operation
            .errors
            .iter()
            .flat_map(|list| &list.0)
            .map(declared_type)
            .collect(),
    })
}

fn lifecycle(value: Option<&node::Lifecycle>) -> Option<Lifecycle> {
    value.map(|lifecycle| match lifecycle {
        node::Lifecycle::Planned => Lifecycle::Planned,
    })
}

fn declared_field(field: &node::Field) -> DeclaredField {
    DeclaredField {
        name: field.name.as_str().to_owned(),
        ty: declared_type(&field.ty),
        omittable: field.omittable == Some(true),
    }
}

fn of_data_type(component: &str, data: &DataType) -> DeclaredTypeSpec {
    let methods = data
        .methods()
        .iter()
        .filter(|method| method.lifecycle.is_none())
        .map(|method| method.name.as_str().to_owned())
        .collect();
    match data {
        DataType::Record {
            name,
            binding,
            lifecycle: lc,
            fields,
            ..
        } => DeclaredTypeSpec {
            component: component.to_owned(),
            name: name.as_str().to_owned(),
            binding: binding.as_ref().map(|b| b.as_str().to_owned()),
            kind: if fields.is_some() {
                DeclaredTypeKind::Record
            } else {
                DeclaredTypeKind::Projection
            },
            fields: fields
                .iter()
                .flat_map(|list| &list.0)
                .map(declared_field)
                .collect(),
            variants: Vec::new(),
            methods,
            lifecycle: lifecycle(lc.as_ref()),
        },
        DataType::Enumeration {
            name,
            binding,
            lifecycle: lc,
            values,
            ..
        } => DeclaredTypeSpec {
            component: component.to_owned(),
            name: name.as_str().to_owned(),
            binding: binding.as_ref().map(|b| b.as_str().to_owned()),
            kind: DeclaredTypeKind::Enumeration,
            fields: Vec::new(),
            variants: values
                .0
                .iter()
                .map(|value| match value {
                    EnumValue::Plain(name) => DeclaredVariant {
                        name: name.as_str().to_owned(),
                        fields: Vec::new(),
                    },
                    EnumValue::Carrying(variant) => DeclaredVariant {
                        name: variant.name.as_str().to_owned(),
                        fields: variant.fields.0.iter().map(declared_field).collect(),
                    },
                })
                .collect(),
            methods,
            lifecycle: lifecycle(lc.as_ref()),
        },
        DataType::External { name, reference } => DeclaredTypeSpec {
            component: component.to_owned(),
            name: name.as_str().to_owned(),
            binding: Some(reference.as_str().to_owned()),
            kind: DeclaredTypeKind::External,
            fields: Vec::new(),
            variants: Vec::new(),
            methods,
            lifecycle: None,
        },
        DataType::Alias { name, binding } => DeclaredTypeSpec {
            component: component.to_owned(),
            name: name.as_str().to_owned(),
            binding: Some(binding.as_str().to_owned()),
            kind: DeclaredTypeKind::Alias,
            fields: Vec::new(),
            variants: Vec::new(),
            methods,
            lifecycle: None,
        },
        DataType::Opaque {
            name,
            binding,
            lifecycle: lc,
            ..
        } => DeclaredTypeSpec {
            component: component.to_owned(),
            name: name.as_str().to_owned(),
            binding: binding.as_ref().map(|b| b.as_str().to_owned()),
            kind: DeclaredTypeKind::Opaque,
            fields: Vec::new(),
            variants: Vec::new(),
            methods,
            lifecycle: lifecycle(lc.as_ref()),
        },
    }
}

fn of_constant(component: &str, constant: &Constant) -> DeclaredConstant {
    DeclaredConstant {
        component: component.to_owned(),
        name: constant.name.as_str().to_owned(),
        binding: constant.binding.as_ref().map(|b| b.as_str().to_owned()),
        ty: declared_type(&constant.ty),
        lifecycle: lifecycle(constant.lifecycle.as_ref()),
    }
}

/// The component of a validated marker-6 node, with the grants not yet resolved: Model and Eval read the
/// grants only after `grants` has rewritten them against the providers.
pub(crate) fn project(node: &NodeDocument) -> Result<NodeRead, ParseError> {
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
        // Only the collector can identify the modules at these paths.
        owns: p
            .owns
            .map(|paths| paths.iter().map(|path| path.as_str().to_owned()).collect()),
        exact_modules: Vec::new(),
        responsibilities: p
            .responsibilities
            .iter()
            .map(|text| text.as_str().to_owned())
            .collect(),
        forbidden_responsibilities: p
            .forbidden
            .iter()
            .map(|text| text.as_str().to_owned())
            .collect(),
        requires: None,
        public: selectors(public),
        planned: selectors(planned),
        decided_by: p.decided_by.map(|by| match by {
            node::DecidedBy::Architect => DecidedBy::Architect,
            node::DecidedBy::Agent => DecidedBy::Agent,
        }),
        layer: p.layer.map(|text| text.as_str().to_owned()),
        lifecycle: planned_component.then_some(Lifecycle::Planned),
        path: None,
        scan: match node {
            NodeDocument::Root(root) => match root.scan.as_ref().map(measuring_area) {
                Some(Ok(area)) => area,
                Some(Err(message)) => return Err(invalid(message)),
                None => None,
            },
            NodeDocument::Child(child) => child.scan.as_ref().map(child_measuring_area),
        },
    };
    let (contract_mode, rules, declarations) = match node {
        NodeDocument::Root(root) => (
            root.contract_mode,
            root.rules
                .as_ref()
                .map(|rules| rules.0.clone())
                .unwrap_or_default(),
            root.declarations
                .as_ref()
                .map(|declarations| declarations.0.clone()),
        ),
        NodeDocument::Child(_) => (None, Vec::new(), None),
    };
    Ok(NodeRead {
        component,
        contract_mode,
        rules,
        declarations,
    })
}
