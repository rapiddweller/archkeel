// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The definitions that the scan reads of a file (AD-351, slice 5b-4a): their form, name,
//! visibility and holder. `scan_definitions.rs` fills them and `symbols.rs` writes the records.

use std::collections::BTreeSet;

use archkeel_facts::type_shape::TypeShape;

use crate::site::Site;

/// The form of a definition. A `mod` is a file fact, and `impl Trait for T` has no definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Function,
    Struct,
    Enum,
    Trait,
    Constant,
    Static,
    Alias,
    Macro,
}

/// How visible a definition is, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Public,
    /// `pub(crate)`, `pub(super)`, `pub(in path)` and an unexported `macro_rules!`: the spelling.
    Package(String),
    Private,
}

/// What holds a definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Module,
    Impl(ImplType),
    Trait(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImplType {
    pub(crate) local_name: Option<String>,
    pub(crate) written: String,
}

/// A member of the attribute inventory of a struct or enum.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Field {
    pub name: String,
    pub site: Site,
    pub kind: FieldKind,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FieldKind {
    Struct {
        access: Access,
        ty: Option<TypeShape>,
    },
    Variant {
        payload: Option<(TypeShape, Vec<Site>)>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Definition {
    pub form: Form,
    pub name: String,
    /// The inline modules of the file that enclose the definition.
    pub scope: Vec<String>,
    pub access: Access,
    pub owner: Owner,
    pub site: Site,
    pub fields: Vec<Field>,
    /// Why the attribute inventory of a class-like definition is partial; `None` when complete.
    pub fields_partial: Option<&'static str>,
    /// The declared type annotation of a constant or static when read without non-inert attributes.
    pub annotation: Option<TypeShape>,
    /// A function with a `self` parameter.
    pub receiver: bool,
    pub is_async: bool,
    pub is_test: bool,
    /// Only the test build has the function, by an attribute on it or on an inline module.
    pub test_build: bool,
    pub body_end_line: Option<i64>,
    pub signature: Option<Signature>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Signature {
    pub site: Site,
    pub list: Site,
    pub parameters: Vec<(String, Site, Option<Annotation>)>,
    pub return_type: Option<Annotation>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Annotation {
    pub site: Site,
    pub shape: TypeShape,
}

/// What the walk is inside: it decides which members are definitions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Holder {
    #[default]
    Module,
    Impl(ImplType),
    Trait(String, Access),
    /// `impl Trait for T`: the trait declares the members, so the block defines nothing.
    TraitImpl,
}

/// The `self` parameter of a method as written: `self`, `&self` or `&mut self` (with any lifetime
/// and `mut`). A typed `self: X` is no kind: the scan does not read types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelfKind {
    Value,
    Shared,
    Unique,
}

/// The written endpoints of a plain self call within one inherent impl.
#[derive(Debug)]
pub(crate) struct SelfMethod {
    pub(crate) type_name: String,
    pub(crate) source: Site,
    pub(crate) target: Site,
}

#[derive(Debug)]
pub(crate) struct Call {
    pub(crate) scope: Vec<String>,
    pub(crate) owner: Option<(String, Site)>,
    pub(crate) path: Vec<String>,
    pub(crate) expression: String,
    pub(crate) site: Site,
    pub(crate) end_column: i64,
    pub(crate) callee: Option<Site>,
    pub(crate) reason: Option<&'static str>,
    pub(crate) self_method: Option<SelfMethod>,
    pub(crate) syntax: CallSyntax,
}

#[derive(Clone, Debug)]
pub(crate) enum CallSyntax {
    /// The last name of a path with a holder.
    Function(Option<String>),
    /// The number of arguments when the receiver is `self`.
    Method(Option<usize>),
    /// The last name of the macro path.
    Macro(Option<String>),
}

#[derive(Debug, Default)]
pub(crate) struct Calls {
    /// The paths of values and the calls in macro tokens. No call of them is sure.
    pub(crate) loose: Vec<Call>,
    pub(crate) functions: BTreeSet<(Vec<String>, String)>,
    pub(crate) sites: Vec<Call>,
    pub(crate) closures: Vec<Closure>,
    pub(crate) trait_bodies: Vec<TraitBody>,
}

#[derive(Debug)]
pub(crate) struct Closure {
    pub parent: (String, Site),
    pub anchor: (String, Site),
    pub is_async: bool,
}

/// An implementation body can own calls without declaring another trait member.
#[derive(Debug)]
pub(crate) struct TraitBody {
    pub(crate) scope: Vec<String>,
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) site: Site,
    pub(crate) is_async: bool,
    pub(crate) receiver: bool,
}
