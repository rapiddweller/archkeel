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

    /// True for a library of the standard library of a language.
    pub fn standard(&self) -> bool {
        matches!(self.ecosystem, Ecosystem::Standard(_))
    }
}

/// Where the project uses a name in one ecosystem: the file of the importing module and the evidence of one import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameUse {
    ecosystem: Ecosystem,
    file: String,
    evidence: String,
}

impl NameUse {
    /// One use of a name.
    pub fn new(ecosystem: Ecosystem, file: &str, evidence: &str) -> Self {
        Self {
            ecosystem,
            file: file.to_owned(),
            evidence: evidence.to_owned(),
        }
    }
}

/// A dependency that a rule names without an ecosystem, while its sources or its uses span more than one (#3055).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnnamedEcosystem {
    name: String,
    sources: Vec<Ecosystem>,
    uses: Vec<NameUse>,
}

impl UnnamedEcosystem {
    /// The name, the ecosystems of the rule's sources and one use in each ecosystem that uses the name.
    pub fn new(name: &str, sources: Vec<Ecosystem>, uses: Vec<NameUse>) -> Self {
        Self {
            name: name.to_owned(),
            sources,
            uses,
        }
    }
}

impl std::fmt::Display for UnnamedEcosystem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Each ecosystem in the words of the field `ecosystem`, so the reason and the way out agree.
        write!(
            formatter,
            "the rule names {} without an ecosystem; its sources are [",
            self.name
        )?;
        for (index, source) in self.sources.iter().enumerate() {
            let separator = if index == 0 { "" } else { ", " };
            write!(formatter, "{separator}{source}")?;
        }
        formatter.write_str("]")?;
        for used in &self.uses {
            write!(
                formatter,
                "; {} uses it in {} ({})",
                used.ecosystem, used.file, used.evidence
            )?;
        }
        // The way out in the words of the contract: the value of `ecosystem` for each use.
        formatter.write_str(
            "; next: set the rule field `ecosystem` to the library that the rule means:",
        )?;
        for (index, used) in self.uses.iter().enumerate() {
            let separator = if index == 0 { " " } else { " or " };
            write!(formatter, "{separator}{}", used.ecosystem)?;
        }
        formatter.write_str(" (#3055)")
    }
}
