// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Serialized declaration, call, and type evidence.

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
    pub(super) cause: &'static str,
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

#[derive(Serialize)]
pub(super) struct Call {
    pub(super) caller: Place,
    pub(super) target: Option<Place>,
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
