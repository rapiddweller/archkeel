// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The directives and concerns of a Dart source.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Span {
    pub(crate) line: usize,
    pub(crate) end_line: usize,
    pub(crate) column: usize,
    pub(crate) excerpt: String,
    pub(crate) start_byte: usize,
    pub(crate) end_byte: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DirectiveKind {
    Library,
    Import,
    Export,
    Part,
    PartOf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Combinator {
    Show,
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ConcernKind {
    #[serde(rename = "syntax_error")]
    SyntaxError,
    #[serde(rename = "invalid_encoding")]
    InvalidEncoding,
    #[serde(rename = "LanguageVersionError")]
    LanguageVersionError,
    #[serde(rename = "unsupported_directive")]
    UnsupportedDirective,
    #[serde(rename = "unsupported_declaration")]
    UnsupportedDeclaration,
}

impl ConcernKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::SyntaxError => "syntax_error",
            Self::InvalidEncoding => "invalid_encoding",
            Self::LanguageVersionError => "LanguageVersionError",
            Self::UnsupportedDirective => "unsupported_directive",
            Self::UnsupportedDeclaration => "unsupported_declaration",
        }
    }

    pub(crate) fn is_error(self) -> bool {
        matches!(
            self,
            Self::SyntaxError | Self::InvalidEncoding | Self::LanguageVersionError
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Directive {
    pub(crate) kind: DirectiveKind,
    pub(crate) span: Span,
    pub(crate) target: Option<String>,
    #[serde(skip)]
    pub(crate) part_owner_is_uri: bool,
    pub(crate) prefix: Option<String>,
    pub(crate) deferred: bool,
    pub(crate) show: Vec<String>,
    pub(crate) hide: Vec<String>,
    pub(crate) combinators: Vec<(Combinator, Vec<String>)>,
    pub(crate) alternatives: Vec<(String, String)>,
}

impl Directive {
    pub(crate) fn new(kind: DirectiveKind, span: Span, target: Option<String>) -> Self {
        Self {
            kind,
            span,
            target,
            part_owner_is_uri: false,
            prefix: None,
            deferred: false,
            show: Vec::new(),
            hide: Vec::new(),
            combinators: Vec::new(),
            alternatives: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Concern {
    pub(crate) kind: ConcernKind,
    pub(crate) message: String,
    pub(crate) span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Syntax {
    pub(crate) directives: Vec<Directive>,
    pub(crate) concerns: Vec<Concern>,
    pub(crate) first_error: Option<Span>,
    pub(crate) complete: bool,
    pub(crate) language_version: Option<String>,
}

pub(crate) struct Declaration {
    pub name: String,
    pub site: Span,
    pub body: DeclarationBody,
}

pub(crate) enum DeclarationBody {
    Class {
        kind: archkeel_facts::vocab::ClassKind,
        enum_members: Vec<String>,
        fields: Vec<(String, Span)>,
        methods: Vec<Method>,
    },
    FunctionAlias,
    /// A top-level function with a body or an `external` one (AD-2883).
    Function,
}

/// A method of a class, an enum or a mixin, as written: no getter, setter, operator or
/// constructor (AD-2883).
pub(crate) struct Method {
    pub name: String,
    pub site: Span,
    pub is_static: bool,
}

/// One written call: a call, a cascade call or an instance creation (AD-2883). No target is read.
pub(crate) struct CallSite {
    /// The callee as written, for example `a.b`, `..d` or `new A.n`.
    pub expression: String,
    /// The called name, or the whole callee when it has no name, for example `(h)`.
    pub site: Span,
    /// The names of the enclosing function or of the class and method, outermost first. Empty
    /// for a call outside a published function or method.
    pub scope: Vec<String>,
}
