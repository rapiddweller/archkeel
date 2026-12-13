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
#[derive(
    Clone, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize, ::schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct GapData {
    /// The exact runtime site, when the collector can identify it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_site: Option<RuntimeSite>,
    /// The typed runtime window kind of the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_site_kind: Option<RuntimeSiteKind>,
    /// The closed code of the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub runtime_hazard: bool,
    /// The gap can hide a runtime window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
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
    #[serde(default, skip_serializing_if = "omit_effect")]
    pub effect: Option<GapEffect>,
    /// The trojan horse of the site, when the gap is a trojan horse whose reach a contract can declare
    /// (AD-664). A stored facts 11 file spells the key `door`; it reads as an alias (AD-1054).
    #[serde(default, alias = "door", skip_serializing_if = "Option::is_none")]
    pub trojan_horse: Option<TrojanHorseSite>,
}

// Only the linked collector can narrow a global read. Facts 15 keeps the
// resolution gap with its default, wider effect (AD-1560, AD-3429).
fn omit_effect(effect: &Option<GapEffect>) -> bool {
    matches!(effect, None | Some(GapEffect::GlobalRead))
}

/// Identity and source witness for a runtime site.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    ::serde::Serialize,
    ::serde::Deserialize,
    ::schemars::JsonSchema,
)]
pub struct RuntimeSite {
    /// The repository-relative path.
    pub path: String,
    /// The enclosing callable or source module that owns the site.
    pub caller: String,
    /// The measured effect of the site.
    pub witness: RuntimeWitness,
    /// More than one observed source site has this operation anchor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ambiguous: bool,
}

impl RuntimeSite {
    /// Mark operations with the same anchor at different source sites.
    pub fn mark_copies<'a, Id: Copy + PartialEq>(
        sites: impl Iterator<Item = (Id, RuntimeSiteKind, &'a mut Self)>,
    ) {
        let mut anchors = std::collections::BTreeMap::new();
        let mut observed = Vec::new();
        for (id, kind, site) in sites {
            let key = (
                kind,
                site.path.clone(),
                site.caller.clone(),
                site.witness.anchor().to_owned(),
            );
            let first = anchors.entry(key.clone()).or_insert(Some(id));
            if first.is_some_and(|first| first != id) {
                *first = None;
            }
            observed.push((key, site));
        }
        for (key, site) in observed {
            site.ambiguous = anchors.get(&key).is_some_and(Option::is_none);
        }
    }

    /// Bind an anchored operation to the evidence that describes its effect.
    pub fn exact(
        path: &str,
        caller: &str,
        anchor: OperationAnchor,
        evidence: &str,
    ) -> Option<Self> {
        use crate::identity::sha256_hex;

        if evidence.is_empty() {
            return None;
        }
        Some(Self {
            path: path.to_owned(),
            caller: caller.to_owned(),
            witness: RuntimeWitness::ExactOperation {
                digest: sha256_hex(evidence.as_bytes()),
                anchor: anchor.0,
            },
            ambiguous: false,
        })
    }

    /// Bind one observed Python writer and its measured module set.
    pub fn writer(
        path: &str,
        caller: &str,
        anchor: OperationAnchor,
        statement: String,
        modules: Vec<String>,
    ) -> Self {
        Self {
            path: path.to_owned(),
            caller: caller.to_owned(),
            witness: RuntimeWitness::PythonWriter {
                anchor: anchor.0,
                statement,
                modules,
            },
            ambiguous: false,
        }
    }
}

/// The content identity of an operation within its enclosing item.
pub struct OperationAnchor(String);

impl OperationAnchor {
    /// Bind the enclosing item and operation text without using source positions.
    pub fn of(item: &str, expression: &str) -> Option<Self> {
        if expression.is_empty() {
            return None;
        }
        use crate::identity::sha256_hex;
        Some(Self(sha256_hex(
            &serde_json::to_vec(&(item, expression)).ok()?,
        )))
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
    ::serde::Serialize,
    ::serde::Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeWitness {
    /// One observed operation. Its witness says nothing about a run-time target.
    ExactOperation {
        /// The content anchor of the observed operation.
        anchor: String,
        /// The digest of the normalized operation.
        digest: String,
    },
    /// One observed Python writer and the modules it names, if known.
    PythonWriter {
        /// The content anchor of the writer.
        anchor: String,
        /// The token-normalized statement at the writer.
        statement: String,
        /// The sorted unique modules whose symbols the writer can change.
        modules: Vec<String>,
    },
}

impl RuntimeWitness {
    /// The position-independent anchor. Copies of an operation share this anchor.
    pub fn anchor(&self) -> &str {
        match self {
            Self::ExactOperation { anchor, .. } | Self::PythonWriter { anchor, .. } => anchor,
        }
    }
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
    ::serde::Serialize,
    ::serde::Deserialize,
    ::schemars::JsonSchema,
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
    #[serde(alias = "type_script_outside_script")]
    TypescriptOutsideScript,
}

impl crate::envelope::Facts {
    /// Mark duplicate sites and report whether the window inventory is incomplete.
    pub fn mark_ambiguity(&mut self) -> bool {
        use crate::page_load::PageLoadTarget;
        use crate::{GapFact, Section};

        let gaps = self
            .coverage
            .gaps
            .iter_mut()
            .chain(self.sections.iter_mut().flat_map(|section| match section {
                Section::Unknowns(gaps) => gaps.as_mut_slice(),
                _ => &mut [],
            }));
        let mut incomplete = false;
        RuntimeSite::mark_copies(gaps.filter_map(|gap| {
            let data = match &mut gap.data {
                GapFact::CollectionGap(data)
                | GapFact::SourceResolutionGap(data)
                | GapFact::DynamicImportLimit(data)
                | GapFact::PrivateAttributeAccessLimit(data)
                | GapFact::ExceptionGap { data, .. } => data,
            };
            incomplete |= data.window_inventory_incomplete;
            Some((
                gap.evidence_ids
                    .first()
                    .map_or_else(|| gap.id.as_str(), |id| id.as_str()),
                data.runtime_site_kind?,
                data.runtime_site.as_mut()?,
            ))
        }));
        let page_writes = self.page_loads.iter_mut().flatten().flat_map(|load| {
            let writes = match &mut load.target {
                PageLoadTarget::File { outside_writes, .. } => outside_writes.as_mut_slice(),
                PageLoadTarget::Inline { writes } => writes.as_mut_slice(),
                PageLoadTarget::Unresolved(_) => {
                    incomplete = true;
                    &mut []
                }
            };
            incomplete |= writes.iter().any(|write| write.site.is_none());
            writes
        });
        RuntimeSite::mark_copies(page_writes.filter_map(|write| {
            Some((
                write.id.as_str(),
                RuntimeSiteKind::TypescriptOutsideScript,
                write.site.as_mut()?,
            ))
        }));
        incomplete
    }
}
