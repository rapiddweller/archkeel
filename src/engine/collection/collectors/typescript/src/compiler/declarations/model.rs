// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Serialized declaration, call, and type evidence.

use archkeel_facts::limitation::TypescriptCause;
use archkeel_facts::type_shape::{Family, Unproven};
use serde::Serialize;

use crate::compiler::location::Place;

#[derive(Serialize)]
pub(in crate::compiler) struct Declarations {
    pub(super) symbols: Vec<Declaration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) calls: Option<Vec<Call>>,
    pub(super) gaps: Vec<DeclarationGap>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(untagged)]
pub(super) enum Citation {
    Span(Place),
    Line { file: String, line: i64 },
}

#[derive(Serialize)]
pub(super) struct DeclarationGap {
    pub(super) cause: TypescriptCause,
    pub(super) reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) at: Option<Citation>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Access {
    Public,
    Protected,
    Private,
}

#[derive(Serialize)]
pub(super) struct Declaration {
    pub(super) module: String,
    pub(super) name: String,
    pub(super) declared_name: String,
    pub(super) declaration: Citation,
    pub(super) exported: bool,
    pub(super) alias: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) alias_site: Option<Citation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) parent: Option<Citation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) visibility: Option<Access>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) is_test: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) is_static: Option<bool>,
    #[serde(flatten)]
    pub(super) record: Record,
}

/// The distinct compiler outcomes that leave a call without a unique target.
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Unresolved {
    /// The compiler binds the callee name to no symbol.
    NoSymbol,
    /// The callee is a type-only import or a member of one.
    TypeOnlyBinding,
    /// The callee type is `any`, `unknown` or a union.
    UntypedCallee,
    /// The compiler resolves no signature declaration for the call.
    NoSignature,
    /// The resolved signature is not declared by the callee symbol.
    SignatureNotInSymbol,
    /// The construct call does not select a constructor of the named class.
    ConstructorMismatch,
    /// The declaration is not in the index, such as a library or a declaration file.
    TargetNotIndexed,
    /// The callee symbol has several indexed declarations.
    AmbiguousTarget,
    /// The call runs at file level or in a class body. A compiler link needs a function or a method
    /// as its caller.
    OutsideFunction,
}

impl Unresolved {
    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::NoSymbol => "the compiler binds the callee to no symbol",
            Self::TypeOnlyBinding => "the callee is a type-only binding",
            Self::UntypedCallee => "the callee type is any, unknown or a union",
            Self::NoSignature => "the compiler resolves no signature declaration",
            Self::SignatureNotInSymbol => {
                "the resolved signature is not declared by the callee symbol"
            }
            Self::ConstructorMismatch => "the construct call selects no constructor of the class",
            Self::TargetNotIndexed => "the declaration is not in the index",
            Self::AmbiguousTarget => "the callee symbol has several indexed declarations",
            Self::OutsideFunction => {
                "the call runs outside every function and method, so it has no compiler link"
            }
        }
    }
}

#[derive(Serialize)]
pub(super) struct Call {
    /// Absent when the file runs the call as it loads.
    pub(super) caller: Option<Place>,
    pub(super) target: Option<Place>,
    /// Why the compiler gave no unique target. Present exactly when `target` is absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) unresolved: Option<Unresolved>,
    pub(super) site: Place,
    pub(super) expression: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) import_site: Option<Place>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Record {
    Function(Operation),
    Method(Operation),
    Class(Members),
    Enum(Members),
    Interface {
        generic: Vec<&'static str>,
        extends: Vec<Shape>,
        #[serde(flatten)]
        members: Members,
    },
    TypeAlias {
        written: String,
        shape: Shape,
    },
    Const {
        written: Option<String>,
        shape: Option<Shape>,
    },
}

#[derive(Default, Serialize)]
pub(super) struct Members {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) fields: Option<Vec<Field>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) fields_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) methods_complete: Option<bool>,
}

#[derive(Serialize)]
pub(super) struct Field {
    pub(super) name: String,
    pub(super) written: Option<String>,
    pub(super) optional: bool,
    pub(super) shape: Option<Shape>,
    pub(super) declaration: Citation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) visibility: Option<Access>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) is_static: Option<bool>,
}

#[derive(Serialize)]
pub(super) struct Operation {
    #[serde(rename = "async")]
    pub(super) is_async: bool,
    pub(super) generic: Vec<&'static str>,
    pub(super) parameters: Vec<Parameter>,
    pub(super) signature_complete: bool,
    pub(super) returns: Returns,
}

#[derive(Serialize)]
pub(super) struct Parameter {
    pub(super) name: String,
    pub(super) written: Option<String>,
    pub(super) optional: bool,
    pub(super) rest: bool,
    pub(super) default: Option<String>,
    pub(super) shape: Option<Shape>,
}

#[derive(Serialize)]
pub(super) struct Returns {
    pub(super) written: Option<String>,
    pub(super) shape: Option<Shape>,
    pub(super) inferred: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub(super) enum Shape {
    Nothing,
    Primitive {
        text: String,
        name: &'static str,
    },
    Dynamic {
        text: String,
        name: &'static str,
    },
    Literal {
        text: String,
        plain: bool,
    },
    Union {
        text: String,
        arms: Vec<Shape>,
    },
    Collection {
        text: String,
        family: Family,
        name: &'static str,
        args: Vec<Shape>,
        open_end: bool,
    },
    Named {
        text: String,
        binding: Binding,
    },
    Applied {
        text: String,
        head: Box<Shape>,
        args: Vec<Shape>,
    },
}

#[derive(Serialize)]
#[serde(tag = "binding", rename_all = "snake_case")]
pub(super) enum Binding {
    Defined {
        target: String,
        definition: Citation,
    },
    Builtin {
        target: &'static str,
    },
    Imported {
        target: String,
    },
    Unproven {
        cause: Unproven,
    },
}

impl Shape {
    pub(super) fn unsupported(text: String) -> Self {
        Shape::Named {
            text,
            binding: Binding::Unproven {
                cause: Unproven::UnsupportedForm,
            },
        }
    }
}
