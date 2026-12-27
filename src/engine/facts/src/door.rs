// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written sites from a verified Rust compilation (AD-2190).

use serde::{Deserialize, Serialize};

use crate::type_reach::{FactsRefusal, RefusalCause};

closed! {
    /// The compiler evidence that is missing for a written site.
    pub enum UnresolvedCause {
        /// An older receipt does not state a cause.
        Unavailable = "unavailable",
        /// The operand is generic or its dispatch is virtual.
        GenericOrVirtual = "generic_or_virtual" [live BoundCallback] [live WindowedCallback] [live WindowedField],
        /// The site calls a closure.
        ClosureCall = "closure_call",
        /// The compiler has no type-checking result for the site.
        NoTypeck = "no_typeck",
        /// The site comes from a macro expansion.
        MacroGenerated = "macro_generated",
        /// The compiler cannot locate the source span.
        UnlocatedSpan = "unlocated_span",
        /// The module exists only under a configuration that no verified build compiled.
        OutsideConfiguration = "outside_configuration",
        /// The source file is in no module tree, so no build and no scan examined it.
        OutsideModuleTree = "outside_module_tree",
        /// The compiler did not resolve the written binding.
        UnresolvedBinding = "unresolved_binding",
        /// The compiler did not resolve the operation.
        UnresolvedOperation = "unresolved_operation",
        /// The model cannot join a compiler module.
        MissingModuleBinding = "missing_module_binding",
        /// The model cannot join a compiler item binding.
        MissingCompilerBinding = "missing_compiler_binding",
        /// The written-door walk did not visit a compiled item or body.
        UnvisitedCompiledItem = "unvisited_compiled_item",
    }
}

/// One binding in a module in one compiler configuration.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
pub struct Binding {
    /// Scan module that binds the name.
    pub module: String,
    /// Name in the compiler namespace.
    pub name: String,
    /// Nominal compiler identity for operations on the underlying type.
    pub identity: String,
    /// Declaring item before type alias normalization. A constructor names its parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_identity: Option<String>,
    /// A public re-export cites its declaration or the reason the producer cannot cite it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reexport_definition: Option<Result<crate::ids::FactId, crate::type_shape::Unproven>>,
    /// The binding is exposed to another module.
    pub exposed: bool,
}

/// The item that a written entry or a selected operation uses.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
pub enum Use {
    /// A written path or declaration that binds to a crate outside the scanned workspace.
    External {
        /// The dependency's crate name from rustc, independent of its written alias.
        krate: String,
        /// The stable compiler crate identity.
        identity: String,
        /// Compiler spelling of a bound macro invocation, when this door came from expansion.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        macro_path: Option<String>,
    },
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
        /// Definition module and name when this binding re-exports a workspace item.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<(String, String)>,
        /// A member selection through this binding, with its name or missing evidence.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member: Option<Result<String, UnresolvedCause>>,
    },
    /// An operation that uses a resolved item.
    Operation {
        /// Scan module of the owner, absent for an external owner.
        module: Option<String>,
        /// Compiler-resolved module on the written receiver route, when known.
        facade: Option<String>,
        /// Owner name for diagnostics.
        name: String,
        /// Compiler definition hash of the owner, absent for a built-in type.
        owner: Option<String>,
        /// Compiler definition hash of the selected item.
        callable: String,
        /// Name of the selected item when the compiler proves it belongs to the owner.
        member: Option<String>,
        /// The compiler selected a field on this owner.
        field: bool,
        /// Compiler visibility of the selected field, absent without proof.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        field_public: Option<bool>,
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

/// The role of the Cargo target that supplied a written site.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SourceTarget {
    /// A library or another target with no executable consumer role.
    #[default]
    Other,
    /// A production binary.
    Bin,
    /// A Cargo build script.
    BuildScript,
    /// A test target or a target compiled as a test harness.
    Test,
}

/// One authored site; the compiler's configuration is the containing `Configuration`.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
pub struct Site {
    /// Scan module where the author wrote the site.
    pub source: String,
    /// Cargo target that compiled the source, when the receipt states its role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_kind: Option<SourceTarget>,
    /// A written entry from an executable target to a different Cargo target.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_crate: bool,
    /// Evidence ID for the written span.
    pub evidence: String,
    /// Disambiguates sites that have no usable source span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// The compiler binding or operation.
    pub used: Use,
}

/// Identities compare only inside this configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
pub struct Configuration {
    /// Build configuration ID.
    pub name: String,
    /// Bindings available in this configuration.
    pub bindings: Vec<Binding>,
    /// Sites active in this configuration.
    pub sites: Vec<Site>,
}

/// Why a Rust reply has no compiler facts for its written sites (AD-2260 rules 5 and 14).
///
/// `NotConfigured` means that no facts were requested or the compiler premise is missing.
/// `Failed` means that facts were requested and did not come, including when a build is denied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Unavailability {
    /// No compiler facts were asked for or allowed.
    NotConfigured,
    /// Compiler facts were asked for and the check failed for this typed cause.
    Failed {
        /// The stable cause of the failure.
        cause: RefusalCause,
    },
}

impl Unavailability {
    /// The state that one typed refusal of the facts producer means.
    pub fn of(refusal: &FactsRefusal) -> Self {
        match refusal.cause {
            RefusalCause::MissingPremise => Self::NotConfigured,
            cause => Self::Failed { cause },
        }
    }
}

/// Code that only another platform builds. The scope premise names the checked platform, so the row
/// holds no rule and claims nothing about the code (AD-2406).
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
pub struct PlatformGap {
    /// The source file of the item.
    pub file: String,
    /// The first line of the item.
    pub line: i64,
    /// The condition that removes the item.
    pub cfg: String,
}

/// Available only from the linked Rust worker. An incomplete inventory keeps a door held.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
pub struct WrittenSites {
    /// Why there are no compiler facts, when there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<Unavailability>,
    /// The verified builds cover the requested inventory.
    pub complete: bool,
    /// One inventory per verified configuration.
    pub configurations: Vec<Configuration>,
    /// The platform-only items that no verified configuration builds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platform_coverage: Vec<PlatformGap>,
}
