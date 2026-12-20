// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The language key of a scan.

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

impl Language {
    /// The languages in catalogue order.
    pub const ALL: [Self; 6] = [
        Self::Python,
        Self::Dart,
        Self::TypeScript,
        Self::Rust,
        Self::Java,
        Self::Kotlin,
    ];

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
