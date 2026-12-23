// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Byte ranges exchanged between a grammar and the syntax inventory.

use std::ops::Range;

/// UTF-8 byte ranges of the written names in a single source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Declaration {
    /// Canonical written name to compare with the file module.
    ModuleName(String),
    /// A hidden declaration can affect this package, or any package if unknown.
    IncompleteNames(Option<String>),
    /// A written direct import of one module.
    Import(Range<usize>),
    /// An observation that can hide a dependency. The grammar supplies the explanation.
    ImportGap(Range<usize>, String),
    /// A simple name that can refer to a declaration without an import.
    ImplicitName(Range<usize>, String),
    /// A top-level class.
    Class(Range<usize>),
    /// A method directly inside a supported class.
    Method {
        /// Method name.
        name: Range<usize>,
        /// Enclosing class name.
        owner: Range<usize>,
    },
    /// A top-level function.
    Function(Range<usize>),
    /// A written call. It names no target.
    Call {
        /// The written callee.
        callee: Range<usize>,
        /// The full call. Its ends identify the site.
        site: Range<usize>,
        /// Name of the enclosing function or method, if written.
        caller: Option<Range<usize>>,
    },
    /// The grammar saw the declaration but cannot report the symbol or its owner.
    SymbolGap(Range<usize>),
    /// The grammar cannot bound the effect of this gap.
    Gap(Range<usize>),
}
