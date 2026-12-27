// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The language key of a scan.

use serde::{Deserialize, Serialize};

/// The layout that a producer can establish for a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// The producer proves the local package map from the files of the project.
    ProjectFiles,
    /// The producer reports direct imports inside its roots, without closure.
    DirectImports,
    /// The producer does not establish a local package map.
    Other,
}

/// Whether the host retains a gap between modules of an allowed pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairGapDrop {
    /// The host drops the gap before evaluation.
    Allowed,
    /// The host keeps every pair gap.
    Never,
}

/// How a producer identifies the target of an import (AD-372, AD-450).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetMarks {
    /// The mark distinguishes an external package from a builtin.
    Typed,
    /// The target is identified by the scope of its module.
    ByModule,
}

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

macro_rules! language_profiles {
    ($($(#[$lang_doc:meta])* $name:ident = $language:literal,
        $(#[$profile_doc:meta])* $profile:literal,
        ecosystem: $ecosystem:ident, imports: $imports:ident, layout: $layout:ident,
        targets: $targets:ident, pair_gaps: $pair_gaps:ident, builtin_aliases: $builtin_aliases:literal,
        cycle_scope: $cycle_scope:literal, open_namespace: $open_namespace:literal,
        written_sites: $written_sites:literal, public_symbols: $public_symbols:literal,
        constructs: $constructs:literal, windows: $windows:literal, repository_paths: $repository_paths:literal;
    )*) => {
        closed! {
            /// The language of a scan, independent of the collector that produced its facts.
            pub enum Language { $($(#[$lang_doc])* $name = $language,)* }
        }

        closed! {
            /// The source profile of a reply: the language analyzer that wrote it.
            pub enum Profile { $($(#[$profile_doc])* $name = $profile,)* }
        }

        impl Profile {
            /// The source language of the registered collector.
            pub fn language(self) -> Language {
                match self { $(Self::$name => Language::$name,)* }
            }

            /// How the rules read the import targets of this profile.
            pub fn target_marks(self) -> TargetMarks {
                match self { $(Self::$name => TargetMarks::$targets,)* }
            }

            /// What the host does with an allowed pair gap of this profile.
            pub fn pair_gap_drop(self) -> PairGapDrop {
                match self { $(Self::$name => PairGapDrop::$pair_gaps,)* }
            }
        }

        impl Language {
            pub(crate) fn symbol_gap(self) -> &'static str {
                match self { $(Self::$name => concat!("the ", $language, " collector states no symbol facts"),)* }
            }

            pub(crate) fn read_gap(self) -> &'static str {
                match self { $(Self::$name => concat!("the ", $language, " collector records no member read"),)* }
            }

            /// The language name for a person.
            pub fn display_name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name),)* }
            }

            /// The kind of import inventory the producer can supply.
            pub fn imports(self) -> ImportEvidence {
                match self { $(Self::$name => ImportEvidence::$imports,)* }
            }

            /// The layout available for structural proof.
            pub fn layout(self) -> Layout {
                match self { $(Self::$name => Layout::$layout,)* }
            }

            /// The collector uses `module_identity` on paths relative to the repository.
            pub(crate) fn repository_paths(self) -> bool {
                match self { $(Self::$name => $repository_paths,)* }
            }

            /// A built-in module has more than one written form, such as `events` and `node:events`.
            pub fn several_builtin_forms(self) -> bool {
                match self { $(Self::$name => $builtin_aliases,)* }
            }

            /// Whether a scan root can hold more than one top-level package.
            pub(crate) fn open_namespace(self) -> bool {
                match self { $(Self::$name => $open_namespace,)* }
            }

            /// Boundary proofs need compiler bindings in addition to the source inventory.
            pub fn written_sites_required(self) -> bool {
                match self { $(Self::$name => $written_sites,)* }
            }

            /// The producer can inventory public declarations and report missing names.
            pub fn public_symbols(self) -> bool {
                match self { $(Self::$name => $public_symbols,)* }
            }

            /// The producer covers the default set of written constructs.
            pub fn construct_defaults(self) -> bool {
                match self { $(Self::$name => $constructs,)* }
            }

            /// The producer can report runtime windows, including gaps in that inventory.
            pub fn runtime_windows(self) -> bool {
                match self { $(Self::$name => $windows,)* }
            }
        }

        impl Ecosystem {
            /// The package ecosystem of `language`. Java and Kotlin share Maven.
            pub fn of(language: Language) -> Self {
                match language { $(Language::$name => Self::$ecosystem,)* }
            }
        }

        /// A producer must prove it reads each local package, or state a gap (AD-500).
        pub(crate) fn proves_cycle_scope(profile: Profile) -> bool {
            match profile { $(Profile::$name => $cycle_scope,)* }
        }
    };
}

language_profiles! {
    /// Python.
    Python = "python",
    /// The Python analyzer.
    "archkeel-python-analyzer",
    ecosystem: PyPI, imports: Symbols, layout: ProjectFiles,
    targets: ByModule, pair_gaps: Never, builtin_aliases: false,
    cycle_scope: true, open_namespace: true, written_sites: false, public_symbols: true,
    constructs: true, windows: true, repository_paths: false;

    /// Dart.
    Dart = "dart",
    /// The Dart analyzer.
    "archkeel-dart-analyzer",
    ecosystem: Pub, imports: Modules, layout: ProjectFiles,
    targets: ByModule, pair_gaps: Never, builtin_aliases: false,
    cycle_scope: true, open_namespace: false, written_sites: false, public_symbols: false,
    constructs: false, windows: true, repository_paths: false;

    /// TypeScript.
    TypeScript = "typescript",
    /// The TypeScript import reader.
    "archkeel-typescript-imports",
    ecosystem: Npm, imports: Modules, layout: ProjectFiles,
    targets: Typed, pair_gaps: Never, builtin_aliases: true,
    cycle_scope: true, open_namespace: false, written_sites: false, public_symbols: true,
    constructs: false, windows: true, repository_paths: true;

    /// Rust.
    Rust = "rust",
    /// The Rust import reader.
    "archkeel-rust-imports",
    ecosystem: Cargo, imports: Symbols, layout: ProjectFiles,
    targets: Typed, pair_gaps: Allowed, builtin_aliases: false,
    cycle_scope: true, open_namespace: false, written_sites: true, public_symbols: true,
    constructs: false, windows: true, repository_paths: false;

    /// Java.
    Java = "java",
    /// Linked Java syntax evidence. Protocol 15 cannot replay this profile.
    #[serde(skip_deserializing)]
    "archkeel-java-syntax",
    ecosystem: Maven, imports: DirectModules, layout: Other,
    targets: ByModule, pair_gaps: Never, builtin_aliases: false,
    cycle_scope: false, open_namespace: true, written_sites: false, public_symbols: false,
    constructs: false, windows: false, repository_paths: false;

    /// Kotlin.
    Kotlin = "kotlin",
    /// Linked Kotlin syntax evidence. Protocol 15 cannot replay this profile.
    #[serde(skip_deserializing)]
    "archkeel-kotlin-syntax",
    ecosystem: Maven, imports: None, layout: Other,
    targets: ByModule, pair_gaps: Never, builtin_aliases: false,
    cycle_scope: false, open_namespace: true, written_sites: false, public_symbols: false,
    constructs: false, windows: false, repository_paths: false;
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
    /// Compare standard libraries exactly, even when two producers share a registry.
    pub fn library(self) -> Library {
        match self {
            Self::Standard(language) => Library {
                registry: Self::of(language),
                standard: Some(language),
            },
            registry => Library {
                registry,
                standard: None,
            },
        }
    }
}

/// The source of a library. Only Report reads its contract spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Library {
    registry: Ecosystem,
    standard: Option<Language>,
}

impl Library {
    /// True for a standard library.
    pub fn standard(self) -> bool {
        self.standard.is_some()
    }

    /// The registry that also supplies packages for this source.
    pub fn registry(self) -> Self {
        Self {
            registry: self.registry,
            standard: None,
        }
    }

    /// The spelling of the source in a dependency rule.
    pub fn ecosystem(self) -> Ecosystem {
        self.standard.map_or(self.registry, Ecosystem::Standard)
    }
}

impl std::fmt::Debug for Library {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Library")
            .field("standard", &self.standard())
            .finish_non_exhaustive()
    }
}

/// Where the project uses a name in one ecosystem: the file of the importing module and the evidence of one import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameUse {
    library: Library,
    file: String,
    evidence: String,
}

impl NameUse {
    /// One use of a name.
    pub fn new(library: Library, file: &str, evidence: &str) -> Self {
        Self {
            library,
            file: file.to_owned(),
            evidence: evidence.to_owned(),
        }
    }
}

/// A dependency that a rule names without an ecosystem, while its sources or its uses span more than one (#3055).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnnamedEcosystem {
    name: String,
    sources: Vec<Library>,
    uses: Vec<NameUse>,
}

impl UnnamedEcosystem {
    /// The name, the ecosystems of the rule's sources and one use in each ecosystem that uses the name.
    pub fn new(name: &str, sources: Vec<Library>, uses: Vec<NameUse>) -> Self {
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
            write!(formatter, "{separator}{}", source.ecosystem())?;
        }
        formatter.write_str("]")?;
        for used in &self.uses {
            write!(
                formatter,
                "; {} uses it in {} ({})",
                used.library.ecosystem(),
                used.file,
                used.evidence
            )?;
        }
        // The way out in the words of the contract: the value of `ecosystem` for each use.
        formatter.write_str(
            "; next: set the rule field `ecosystem` to the library that the rule means:",
        )?;
        for (index, used) in self.uses.iter().enumerate() {
            let separator = if index == 0 { " " } else { " or " };
            write!(formatter, "{separator}{}", used.library.ecosystem())?;
        }
        formatter.write_str(" (#3055)")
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

impl Language {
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
}
