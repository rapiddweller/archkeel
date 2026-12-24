// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The identity of an external library: its ecosystem and its name (#3055). `Graph::library` gives it for the name
//! that a module imports, from the language and the standard library of the part of that module.

use archkeel_facts::language::Ecosystem;

/// An external library that a module imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    ecosystem: Ecosystem,
    name: String,
}

impl Library {
    pub(crate) fn new(ecosystem: Ecosystem, name: &str) -> Self {
        Self {
            ecosystem,
            name: name.to_owned(),
        }
    }

    /// The ecosystem that names the library.
    pub fn ecosystem(&self) -> Ecosystem {
        self.ecosystem
    }

    /// The top-level name of the library.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// True for a library of the standard library of a language.
    pub fn standard(&self) -> bool {
        matches!(self.ecosystem, Ecosystem::Standard(_))
    }
}
