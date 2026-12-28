// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Byte ranges exchanged between a grammar and the syntax inventory.

use std::ops::Range;

use archkeel_facts::vocab::ClassKind;

/// UTF-8 byte ranges of the written names in a single source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Declaration {
    /// Canonical written name to compare with the file module.
    ModuleName(String),
    /// A hidden declaration can affect this package, or any package if unknown.
    IncompleteNames(Option<String>),
    /// A written direct import of one module.
    Import(Range<usize>),
    /// The type of a static import or of an import on demand, which can name a package. The
    /// link is an addition: it closes no gap, because a member can come from a supertype.
    TypeImport(Range<usize>),
    /// A type written in full, in a place where only a type can stand (JLS 6.5.1). It closes no gap.
    QualifiedType(Range<usize>),
    /// An import on demand. It can bring a type or a field that hides a package name.
    ImportOnDemand(Range<usize>),
    /// An observation that can hide a dependency. The grammar supplies the explanation.
    ImportGap(Range<usize>, String),
    /// A simple name that can refer to a declaration without an import.
    ImplicitName(Range<usize>, String),
    /// A top-level type, or a type directly inside a reported type.
    Class {
        /// Type name.
        name: Range<usize>,
        /// The kind of the type. An interface is a `Protocol`, as in the other profiles.
        kind: ClassKind,
        /// Name of the enclosing type, which precedes this type.
        owner: Option<Range<usize>>,
    },
    /// A variable, parameter, type parameter, local type or single static import. It can hide a
    /// package of the same name.
    HiddenName(Range<usize>),
    /// A method directly inside a reported type.
    Method {
        /// Method name.
        name: Range<usize>,
        /// Name of the enclosing type, which precedes this method.
        owner: Range<usize>,
        /// The offset after the declaration, with its body.
        end: usize,
    },
    /// A constructor directly inside a reported type.
    Constructor {
        /// The written name of the constructor.
        name: Range<usize>,
        /// Name of the enclosing type, which precedes this constructor.
        owner: Range<usize>,
        /// The offset after the declaration, with its body.
        end: usize,
    },
    /// A top-level function.
    Function {
        /// Function name.
        name: Range<usize>,
        /// The offset after the declaration, with its body.
        end: usize,
    },
    /// A written call. It names no target.
    Call {
        /// The written callee.
        callee: Range<usize>,
        /// The full call. Its ends identify the site.
        site: Range<usize>,
        /// Name of the enclosing function, method or constructor, if reported.
        caller: Option<Range<usize>>,
    },
    /// The grammar saw the declaration but cannot report the symbol or its owner.
    SymbolGap(Range<usize>),
    /// The grammar cannot bound the effect of this gap.
    Gap(Range<usize>),
}

impl Declaration {
    /// The range of the written name, if the declaration has one in the file.
    pub(crate) fn written(&self) -> Option<&Range<usize>> {
        match self {
            Declaration::ModuleName(_) | Declaration::IncompleteNames(_) => None,
            Declaration::Import(name)
            | Declaration::TypeImport(name)
            | Declaration::QualifiedType(name)
            | Declaration::ImportOnDemand(name)
            | Declaration::ImportGap(name, _)
            | Declaration::ImplicitName(name, _)
            | Declaration::HiddenName(name)
            | Declaration::Class { name, .. }
            | Declaration::Method { name, .. }
            | Declaration::Constructor { name, .. }
            | Declaration::Function { name, .. }
            | Declaration::Call { callee: name, .. }
            | Declaration::SymbolGap(name)
            | Declaration::Gap(name) => Some(name),
        }
    }

    /// The offset after a callable declaration and its body.
    pub(crate) fn end(&self) -> Option<usize> {
        match self {
            Declaration::Method { end, .. }
            | Declaration::Constructor { end, .. }
            | Declaration::Function { end, .. } => Some(*end),
            _ => None,
        }
    }
}
