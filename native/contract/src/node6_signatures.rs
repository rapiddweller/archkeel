// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared signatures of a marker-6 tree, as typed data (the interface between the Contract and the
//! conformity of Eval). The Contract owns what is declared. It states nothing about the code.

use crate::node6::{Operation, TypeExpr};
use crate::node6_semantic::{parts, Entry};

/// A declared type: a builtin or a declared type by name (`Name` or `component.Name`), or a form of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclaredType {
    /// A builtin (`bool integer number text bytes unit`) or a declared type, as written.
    Name(String),
    /// The value may be null.
    Optional(Box<DeclaredType>),
    /// A list.
    List(Box<DeclaredType>),
    /// A map: key, value.
    Map(Box<DeclaredType>, Box<DeclaredType>),
    /// A result: value, error.
    Result(Box<DeclaredType>, Box<DeclaredType>),
    /// A tuple of two or more.
    Tuple(Vec<DeclaredType>),
}

/// One declared parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredParameter {
    /// The name of the parameter.
    pub name: String,
    /// The declared type.
    pub ty: DeclaredType,
    /// True when the argument may be left out.
    pub omittable: bool,
}

/// The declared signature of one operation. Only an operation that declares a signature is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredSignature {
    /// The component that declares it.
    pub component: String,
    /// `interface.operation`, or `Type.method` for a method of a declared type.
    pub operation: String,
    /// The explicit `module:Name` binding, when the contract states one.
    pub binding: Option<String>,
    /// The parameters in order.
    pub parameters: Vec<DeclaredParameter>,
    /// The declared return type.
    pub returns: DeclaredType,
    /// True when the operation is declared `async`.
    pub is_async: bool,
}

pub(crate) fn declared_type(expr: &TypeExpr) -> DeclaredType {
    let boxed = |inner: &TypeExpr| Box::new(declared_type(inner));
    match expr {
        TypeExpr::Name(name) => DeclaredType::Name(name.as_str().to_owned()),
        TypeExpr::Optional(inner) => DeclaredType::Optional(boxed(&inner.optional)),
        TypeExpr::List(inner) => DeclaredType::List(boxed(&inner.list)),
        TypeExpr::Map(pair) => DeclaredType::Map(boxed(&pair.map.0), boxed(&pair.map.1)),
        TypeExpr::Result(pair) => {
            DeclaredType::Result(boxed(&pair.result.0), boxed(&pair.result.1))
        }
        TypeExpr::Tuple(tuple) => {
            DeclaredType::Tuple(tuple.tuple.0.iter().map(declared_type).collect())
        }
    }
}

pub(crate) fn of_operation(
    component: &str,
    place: &str,
    operation: &Operation,
) -> Option<DeclaredSignature> {
    let signature = operation.signature.as_ref()?;
    Some(DeclaredSignature {
        component: component.to_owned(),
        operation: format!("{place}.{}", operation.name.as_str()),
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
    })
}

/// The declared signatures of every node of the tree, in tree order.
pub(crate) fn declared(entries: &[Entry<'_>]) -> Vec<DeclaredSignature> {
    let mut found = Vec::new();
    for entry in entries {
        let node = parts(entry.node);
        for interface in node.provides {
            for operation in &interface.operations.0 {
                found.extend(of_operation(node.id, interface.id.as_str(), operation));
            }
        }
        for data in node.types {
            for method in data.methods() {
                found.extend(of_operation(node.id, data.name(), method));
            }
        }
    }
    found
}
