// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared data types, constants, and grant member-use entries of a marker-6 tree, projected
//! as typed data for Eval. The Contract owns what is declared; Eval decides conformity.

use crate::model::Lifecycle;
use crate::node6::{self, Constant, DataType, EnumValue, Field};
use crate::node6_semantic::{parts, Entry};
use crate::node6_signatures::{declared_type, of_operation, DeclaredSignature, DeclaredType};

/// One `grant.uses` entry projected onto a `Requirement`: the provider type and allowed members.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct MemberUse {
    /// The declared provider type name (`Use.type`).
    pub type_name: String,
    /// The provider type's explicit `module:Name` binding, when declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_binding: Option<String>,
    /// The provider type members (fields, variants, or methods) that the consumer may use.
    pub members: Vec<String>,
}

/// The declared kind of a marker-6 `DataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclaredTypeKind {
    /// An opaque type whose members are hidden unless explicitly declared as methods.
    Opaque,
    /// A record type with named fields.
    Record,
    /// An enumeration type with plain or field-carrying variants.
    Enumeration,
}

/// One declared field of a record type or a carrying enumeration variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredField {
    /// The name of the field.
    pub name: String,
    /// The declared type of the field.
    pub ty: DeclaredType,
    /// True when the field may be omitted.
    pub omittable: bool,
}

/// One declared variant of an enumeration type: plain (`fields` empty) or carrying fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredVariant {
    /// The name of the variant.
    pub name: String,
    /// The fields carried by the variant (empty for a plain enumeration value).
    pub fields: Vec<DeclaredField>,
}

/// One declared `DataType` of a marker-6 node, projected for Eval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredTypeSpec {
    /// The component that declares the type.
    pub component: String,
    /// The declared type name.
    pub name: String,
    /// The explicit `module:Name` binding, when the contract states one.
    pub binding: Option<String>,
    /// Whether the type is opaque, a record, or an enumeration.
    pub kind: DeclaredTypeKind,
    /// The declared fields of a record type (empty for opaque and enumeration types).
    pub fields: Vec<DeclaredField>,
    /// The declared variants of an enumeration type (empty for opaque and record types).
    pub variants: Vec<DeclaredVariant>,
    /// The declared methods that state a signature, in declaration order.
    pub methods: Vec<DeclaredSignature>,
    /// The declared lifecycle, when planned (`None` when built).
    pub lifecycle: Option<Lifecycle>,
}

/// One declared `Constant` of a marker-6 node, projected for Eval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredConstant {
    /// The component that declares the constant.
    pub component: String,
    /// The declared constant name.
    pub name: String,
    /// The explicit `module:Name` binding, when the contract states one.
    pub binding: Option<String>,
    /// The declared type of the constant.
    pub ty: DeclaredType,
    /// The declared lifecycle, when planned (`None` when built).
    pub lifecycle: Option<Lifecycle>,
}

fn lifecycle(value: Option<&node6::Lifecycle>) -> Option<Lifecycle> {
    value.map(|lifecycle| match lifecycle {
        node6::Lifecycle::Planned => Lifecycle::Planned,
    })
}

fn declared_field(field: &Field) -> DeclaredField {
    DeclaredField {
        name: field.name.as_str().to_owned(),
        ty: declared_type(&field.ty),
        omittable: field.omittable == Some(true),
    }
}

fn of_data_type(component: &str, data: &DataType) -> DeclaredTypeSpec {
    let type_name = data.name();
    let methods = data
        .methods()
        .iter()
        .filter_map(|method| of_operation(component, type_name, method))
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
            kind: DeclaredTypeKind::Record,
            fields: fields.0.iter().map(declared_field).collect(),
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

/// The declared data types of every node of the tree, in tree order.
pub(crate) fn declared_types(entries: &[Entry<'_>]) -> Vec<DeclaredTypeSpec> {
    let mut found = Vec::new();
    for entry in entries {
        let node = parts(entry.node);
        for data in node.types {
            found.push(of_data_type(node.id, data));
        }
    }
    found
}

/// The declared constants of every node of the tree, in tree order.
pub(crate) fn declared_constants(entries: &[Entry<'_>]) -> Vec<DeclaredConstant> {
    let mut found = Vec::new();
    for entry in entries {
        let node = parts(entry.node);
        for constant in node.constants {
            found.push(of_constant(node.id, constant));
        }
    }
    found
}

#[cfg(test)]
#[path = "node6_declarations_tests.rs"]
mod tests;
