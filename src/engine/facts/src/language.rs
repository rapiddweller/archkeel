// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The language key of a scan.

use serde::{Deserialize, Serialize};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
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

/// The ecosystem that names an external library: a package registry, or the standard library of a language. A name
/// alone is no identity: `tempfile` is a Cargo crate and a module of the Python standard library (#3055).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Ecosystem {
    /// crates.io.
    Cargo,
    /// The Python Package Index.
    PyPI,
    /// The npm registry.
    Npm,
    /// pub.dev.
    Pub,
    /// Maven repositories.
    Maven,
    /// The standard library of a language.
    Standard(Language),
}

impl Ecosystem {
    /// The package ecosystem of `language`. Java and Kotlin share Maven.
    pub fn of(language: Language) -> Self {
        match language {
            Language::Python => Self::PyPI,
            Language::Dart => Self::Pub,
            Language::TypeScript => Self::Npm,
            Language::Rust => Self::Cargo,
            Language::Java | Language::Kotlin => Self::Maven,
        }
    }

    /// The package ecosystem of this library's language: a contract rule names a package of that ecosystem.
    pub fn family(self) -> Self {
        match self {
            Self::Standard(language) => Self::of(language),
            package => package,
        }
    }
}

/// The value of the contract field `ecosystem` that names this ecosystem, as JSON: `"cargo"` or
/// `{"standard":"python"}`. The serde attributes above are the one source of the words.
impl std::fmt::Display for Ecosystem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = serde_json::to_string(self).map_err(|_| std::fmt::Error)?;
        formatter.write_str(&value)
    }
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
    /// Whether the scan roots can hold several top packages, so that the namespace can be empty:
    /// Python import roots and JVM source set roots (AD-4469).
    pub(crate) fn open_namespace(self) -> bool {
        matches!(self, Self::Python | Self::Java | Self::Kotlin)
    }

    /// The linked languages, in profile registration order.
    pub fn all() -> impl Iterator<Item = Self> {
        Profile::ALL.iter().map(|profile| profile.language())
    }

    /// File extensions from the same table that the draft uses to account for unread files.
    pub fn source_extensions(self) -> impl Iterator<Item = &'static str> {
        include_str!("../../../../data/archkeel-source-suffixes.txt")
            .lines()
            .filter_map(|row| row.split_once(" ."))
            .filter_map(move |(language, extension)| {
                (language == self.as_str()).then_some(extension)
            })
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

    /// A built-in module of the language has more than one written form, for example `events`
    /// and `node:events` or `fs` and `fs/promises`: one name cannot prove that the module is
    /// not used in another form (#3085).
    pub fn several_builtin_forms(self) -> bool {
        match self {
            Self::TypeScript => true,
            Self::Python | Self::Dart | Self::Rust | Self::Java | Self::Kotlin => false,
        }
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
