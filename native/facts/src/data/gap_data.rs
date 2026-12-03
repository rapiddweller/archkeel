// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The data of a gap of the coverage or of the `unknowns` section. It has a file of its own, with
//! no macro call at module level, so the scan of the Rust collector places the type.

use crate::data::gap_effect::GapEffect;
use crate::data::trojan_horse::TrojanHorseSite;
use crate::ids::ModuleName;
use crate::reason::ReasonCode;
use crate::vocab::{ResolutionDimension, SiteNamespace};

/// An UNKNOWN gap of the coverage or of the `unknowns` section.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GapData {
    /// The exact runtime site, when the collector can identify it.
    #[serde(skip)]
    pub runtime_site: Option<RuntimeSite>,
    /// The typed runtime window kind of the site.
    #[serde(skip)]
    pub runtime_site_kind: Option<RuntimeSiteKind>,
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
    /// The gap can hide a runtime window.
    #[serde(skip)]
    pub window_inventory_incomplete: bool,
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
}

/// Identity and source witness for a runtime site.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
pub struct RuntimeSite {
    /// The repository-relative path.
    pub path: String,
    /// The enclosing callable or source module that owns the site.
    pub caller: String,
    /// The measured effect of the site.
    pub witness: RuntimeWitness,
}

impl RuntimeSite {
    /// Bind an observed operation to its source position and the bytes of its normalized expression.
    pub fn exact(path: &str, caller: &str, position: &str, expression: &str) -> Option<Self> {
        use crate::identity::sha256_hex;

        if expression.is_empty() || position.is_empty() {
            return None;
        }
        let digest = sha256_hex(expression.as_bytes());
        let anchor = sha256_hex(format!("{position}\0{digest}").as_bytes());
        Some(Self {
            path: path.to_owned(),
            caller: caller.to_owned(),
            witness: RuntimeWitness::ExactOperation { anchor, digest },
        })
    }
}

/// A typed fact that identifies a runtime effect.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeWitness {
    /// One observed operation. Its witness says nothing about a run-time target.
    ExactOperation {
        /// The content anchor at this source position.
        anchor: String,
        /// The digest of the normalized operation.
        digest: String,
    },
    /// The token-normalized source of a Python expression.
    PythonOperation {
        /// The written operation.
        operation: String,
        /// The token-normalized enclosing expression.
        statement: String,
    },
    /// One observed Python module writer and its measured effect.
    PythonWriter {
        /// The gap identity of the writer (AD-2471).
        site_id: String,
        /// The token-normalized statement at the writer.
        statement: String,
        /// The sorted unique modules whose symbols the writer can change.
        modules: Vec<String>,
    },
    /// The sorted unique names written by an outside script.
    GlobalNames(Vec<String>),
}

/// The runtime window kind stated by the collector.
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
#[serde(rename_all = "snake_case")]
pub enum RuntimeSiteKind {
    /// A run-time loader with no proved fixed target.
    DynamicImport,
    /// A Python run-time operation other than a loader.
    PythonRuntime,
    /// A TypeScript run-time operation other than a loader.
    TypescriptRuntime,
    /// A Dart mirror operation.
    DartMirror,
    /// A Dart isolate operation.
    DartIsolate,
    /// A compiler-observed Rust indirect call or callback handover.
    RustDispatch,
    /// A Python runtime effect.
    PythonImportSystem,
    /// A written Python module namespace change.
    PythonWriter,
    /// A TypeScript outside-script global write.
    TypeScriptOutsideScript,
}
