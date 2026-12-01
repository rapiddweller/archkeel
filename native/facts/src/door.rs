// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written sites from a verified Rust compilation (AD-2190).

use serde::{Deserialize, Serialize};

closed! {
    /// The compiler evidence that is missing for a written site.
    pub enum UnresolvedCause {
        /// An older receipt does not state a cause.
        Unavailable = "unavailable",
        /// The operand is generic or its dispatch is virtual.
        GenericOrVirtual = "generic_or_virtual",
        /// The site calls a closure.
        ClosureCall = "closure_call",
        /// The compiler has no type-checking result for the site.
        NoTypeck = "no_typeck",
        /// The site comes from a macro expansion.
        MacroGenerated = "macro_generated",
        /// The compiler cannot locate the source span.
        UnlocatedSpan = "unlocated_span",
        /// The site is outside the built configuration.
        OutsideConfiguration = "outside_configuration",
        /// The compiler did not resolve the written binding.
        UnresolvedBinding = "unresolved_binding",
        /// The compiler did not resolve the operation.
        UnresolvedOperation = "unresolved_operation",
        /// The model cannot join a compiler module.
        MissingModuleBinding = "missing_module_binding",
        /// The model cannot join a compiler item binding.
        MissingCompilerBinding = "missing_compiler_binding",
    }
}

/// One binding in a module in one compiler configuration.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Binding {
    /// Scan module that binds the name.
    pub module: String,
    /// Name in the compiler namespace.
    pub name: String,
    /// Stable compiler definition hash.
    pub identity: String,
    /// The binding is exposed to another module.
    pub exposed: bool,
}

/// The item that a written entry or a selected operation uses.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Use {
    /// A binding reached through a written path.
    Entry {
        /// Scan module that binds this segment.
        module: String,
        /// Written name, absent for a module namespace.
        name: Option<String>,
        /// Compiler definition hash of the binding.
        identity: String,
        /// The path continues through this namespace.
        prefix: bool,
    },
    /// An operation that uses a resolved item.
    Operation {
        /// Scan module of the owner, absent for an external owner.
        module: Option<String>,
        /// Compiler crate root that can publish the owner.
        facade: Option<String>,
        /// Owner name for diagnostics.
        name: String,
        /// Compiler definition hash of the owner, absent for a built-in type.
        owner: Option<String>,
        /// Compiler definition hash of the selected item.
        callable: String,
        /// A written path has not already checked the nominal owner.
        nominal: bool,
        /// Scan module that supplies the implementation.
        implementation: Option<String>,
    },
    /// A declaration that publishes a name.
    Publication {
        /// Name introduced by the re-export.
        name: String,
    },
    /// The compiler facts do not prove a unique binding or owner.
    Unresolved(UnresolvedCause),
}

/// One authored site; the compiler's configuration is the containing `Configuration`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Site {
    /// Scan module where the author wrote the site.
    pub source: String,
    /// Evidence ID for the written span.
    pub evidence: String,
    /// The compiler binding or operation.
    pub used: Use,
}

/// Identities compare only inside this configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configuration {
    /// Build configuration ID.
    pub name: String,
    /// Bindings available in this configuration.
    pub bindings: Vec<Binding>,
    /// Sites active in this configuration.
    pub sites: Vec<Site>,
}

/// Available only from the linked Rust worker. An incomplete inventory keeps a door held.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenSites {
    /// The verified builds cover the requested inventory.
    pub complete: bool,
    /// One inventory per verified configuration.
    pub configurations: Vec<Configuration>,
}
