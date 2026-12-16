// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared signatures of a marker-6 tree, as typed data (the interface between the Contract and the
//! conformity of Eval). The Contract owns what is declared. It states nothing about the code.

pub(crate) enum Owner<'a> {
    Interface(&'a str),
    Type(&'a str),
}

impl Owner<'_> {
    pub(crate) fn declaration(&self, name: &str) -> String {
        match self {
            Self::Interface(id) => format!("provides.{id}.{name}"),
            Self::Type(ty) => format!("types.{ty}.methods.{name}"),
        }
    }
}

/// A declared type: a builtin or a declared type by name (`Name` or `component.Name`), or a form of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclaredType {
    /// A builtin (`bool integer number text bytes unit`) or a declared type, as written.
    Name(String),
    /// The value may be null.
    Optional(Box<DeclaredType>),
    /// A list.
    List(Box<DeclaredType>),
    /// Distinct values without a required order.
    Set(Box<DeclaredType>),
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
    /// The path in the component that declares this operation.
    pub declaration: String,
    /// The explicit `module:Name` binding, when the contract states one.
    pub binding: Option<String>,
    /// The parameters in order.
    pub parameters: Vec<DeclaredParameter>,
    /// The declared return type.
    pub returns: DeclaredType,
    /// True when the operation is declared `async`.
    pub is_async: bool,
    /// The declared error types, empty when the operation declares none.
    pub errors: Vec<DeclaredType>,
}
