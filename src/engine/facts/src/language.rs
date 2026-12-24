// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The language key of a scan.

use crate::envelope_vocab::Profile;

/// Import evidence a linked producer can supply. Each run must still prove its scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportEvidence {
    /// No import inventory.
    None,
    /// Direct written imports of local file modules, without a closure claim.
    DirectModules,
    /// Dependencies between modules, without the imported names.
    Modules,
    /// Dependencies with imported names.
    Symbols,
}

/// The language of a scan, independent of the collector that produced its facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// Python.
    Python,
    /// Dart.
    Dart,
    /// TypeScript.
    TypeScript,
    /// Rust.
    Rust,
    /// Java.
    Java,
    /// Kotlin.
    Kotlin,
}

impl Profile {
    /// The source language of the registered collector.
    pub fn language(self) -> Language {
        match self {
            Self::Python => Language::Python,
            Self::Dart => Language::Dart,
            Self::TypeScript => Language::TypeScript,
            Self::Rust => Language::Rust,
            Self::Java => Language::Java,
            Self::Kotlin => Language::Kotlin,
        }
    }
}

impl Language {
    /// The linked languages, in profile registration order.
    pub fn all() -> impl Iterator<Item = Self> {
        Profile::ALL.iter().map(|profile| profile.language())
    }

    /// The kind of import inventory the producer can supply.
    pub fn imports(self) -> ImportEvidence {
        match self {
            Self::Python | Self::Rust => ImportEvidence::Symbols,
            Self::Dart | Self::TypeScript => ImportEvidence::Modules,
            Self::Java => ImportEvidence::DirectModules,
            Self::Kotlin => ImportEvidence::None,
        }
    }

    /// Boundary proofs need compiler bindings in addition to the source inventory.
    pub fn written_sites_required(self) -> bool {
        self == Self::Rust
    }

    /// The producer can inventory public declarations and report missing names.
    pub fn public_symbols(self) -> bool {
        matches!(self, Self::Python | Self::TypeScript | Self::Rust)
    }

    /// The producer covers the default set of written constructs.
    pub fn construct_defaults(self) -> bool {
        self == Self::Python
    }

    /// The producer can report runtime windows, including gaps in that inventory.
    pub fn runtime_windows(self) -> bool {
        matches!(
            self,
            Self::Python | Self::Dart | Self::TypeScript | Self::Rust
        )
    }

    /// The language name for the catalogue.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::Dart => "dart",
            Self::TypeScript => "typescript",
            Self::Rust => "rust",
            Self::Java => "java",
            Self::Kotlin => "kotlin",
        }
    }

    /// The language name for a person.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::Dart => "Dart",
            Self::TypeScript => "TypeScript",
            Self::Rust => "Rust",
            Self::Java => "Java",
            Self::Kotlin => "Kotlin",
        }
    }
}

/// Whether a file holds script source: a runtime-effect gap binds to its script namespace effect
/// only in such a file (AD-4059).
pub fn script_file(path: &str) -> bool {
    [".js", ".ts", ".tsx"]
        .iter()
        .any(|suffix| path.ends_with(suffix))
}
