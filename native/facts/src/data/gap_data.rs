// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The data of a gap of the coverage or of the `unknowns` section. It has a file of its own, with
//! no macro call at module level, so the scan of the Rust collector places the type.

use std::collections::BTreeSet;

use crate::data::gap_effect::GapEffect;
use crate::data::trojan_horse::TrojanHorseSite;
use crate::ids::ModuleName;
use crate::reason::ReasonCode;
use crate::vocab::{ResolutionDimension, SiteNamespace};

/// An UNKNOWN gap of the coverage or of the `unknowns` section.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GapData {
    /// The closed code of the reason.
    #[serde(skip)]
    pub code: Option<ReasonCode>,
    /// The gap is an unresolved dispatch to an internal module in a linked collector reply.
    #[serde(skip)]
    pub dispatch: bool,
    /// The live collector proves that this gap does not hide a written name route.
    #[serde(skip)]
    pub no_name_route: bool,
    /// The site changes the import system (`sys.modules`, a hook, a builtin): the kind
    /// `import_system_change` of the collector (#2239). It is not on the wire.
    #[serde(skip)]
    pub import_system: bool,
    /// A linked collector observed a runtime hazard at this site.
    #[serde(skip)]
    pub runtime_hazard: bool,
    /// The names that the call of an `eval` or `exec` site hands to the code that it runs (#2239).
    /// It is not on the wire: only the live collector states it.
    #[serde(skip)]
    pub namespace: Option<SiteNamespace>,
    /// The reason as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The module that the gap is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<ModuleName>,
    /// The dimension of the resolution that the collector does not prove.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_dimension: Option<ResolutionDimension>,
    /// The annotation that the collector does not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<String>,
    /// The attribute that the gap is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
    /// The path of the file, relative to the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The function that the gap is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// The line of the place, counted from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<i64>,
    /// The message of the failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The parameter that the gap is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    /// The path that the gap is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The module whose import the gap is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_module: Option<ModuleName>,
    /// True when the import sits under `TYPE_CHECKING`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under_type_checking: Option<bool>,
    /// The facts that the gap leaves unknown (AD-564). A gap without an effect leaves the whole
    /// scope unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<GapEffect>,
    /// The trojan horse of the site, when the gap is a trojan horse whose reach a contract can declare
    /// (AD-664). A stored facts 11 file spells the key `door`; it reads as an alias (AD-1054).
    #[serde(default, alias = "door", skip_serializing_if = "Option::is_none")]
    pub trojan_horse: Option<TrojanHorseSite>,
    /// Compiler evidence that explains a retained Rust pair. It does not affect the decision.
    #[serde(skip)]
    pub rust_dispatch: Option<Box<DispatchHold>>,
    /// A linked collector's typed witness for a window pattern. Saved facts carry no authority.
    #[serde(skip)]
    pub platform_global: Option<Box<PlatformGlobalRead>>,
}

/// A standard platform name held only by writes outside the scanned source.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformGlobalRead {
    /// The standard name.
    pub global: String,
    /// The path of the read.
    pub path: String,
    /// The line-independent anchor of the read.
    pub anchor: String,
    /// All inputs that the guard found can rebind this name.
    pub writers: BTreeSet<String>,
    /// Outside files that write this exact name.
    pub named_writers: BTreeSet<String>,
    /// Scanned inputs with a write that the collector cannot bound to a name.
    pub source_blockers: BTreeSet<String>,
}

/// The first compiler result that keeps a Rust module pair.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
pub enum DispatchCause {
    /// The configuration has no facts for the caller.
    NoFacts,
    /// The configuration does not prove a pool of runnable impls.
    NoImpl,
    /// A runnable impl has no named data type in its self type.
    NonAdtSelf,
    /// The caller can hold a type from an impl's self type.
    Reached,
    /// A compiler module has no written owner.
    Incomplete,
}

/// A source file and its line when the evidence locates a specific place.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct DispatchSite {
    /// The file that contains the site.
    pub file: String,
    /// The source line, counted from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<i64>,
}

/// The compiler configuration and available sites of a retained pair.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct DispatchHold {
    /// The caller module.
    pub source: String,
    /// The implementation module.
    pub target: String,
    /// The first cause that prevents exclusion.
    pub cause: DispatchCause,
    /// The verified configuration that keeps the pair.
    pub configuration: String,
    /// The unbound module or the first open Debug hop, when the compiler names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The written caller site, or its module file when no call is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caller: Option<DispatchSite>,
    /// The compiler impl site, or the syntax candidate when there is no compiler witness.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implementation: Option<DispatchSite>,
}
