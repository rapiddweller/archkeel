// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration of one reviewed runtime operation.

use archkeel_facts::data::{RuntimeSiteKind, RuntimeWitness};
use serde::{Deserialize, Serialize};

use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::model::{ContractDigest, DecidedBy, ItemId};
use crate::names::dotted_name;
use crate::paths::normal_relative_path;

/// One kind of window. A kind without a live witness cannot be accepted.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    /// A dynamic import with no proved fixed target.
    DynamicImport,
    /// A Python runtime effect.
    PythonRuntime,
    /// Another TypeScript runtime effect.
    TypescriptRuntime,
    /// A Dart mirror operation.
    DartMirror,
    /// A Dart isolate operation.
    DartIsolate,
    /// An exact Rust compiler-observed indirect call site.
    RustDispatch,
    /// An import-system operation in Python.
    PythonImportSystem,
    /// A written Python module namespace change.
    PythonWriter,
    /// An outside TypeScript script that writes globals.
    TypescriptOutsideScript,
}

// The facts protocol accepts a legacy spelling that the contract grammar rejects.
impl From<RuntimeSiteKind> for WindowKind {
    fn from(kind: RuntimeSiteKind) -> Self {
        match kind {
            RuntimeSiteKind::DynamicImport => Self::DynamicImport,
            RuntimeSiteKind::PythonRuntime => Self::PythonRuntime,
            RuntimeSiteKind::TypescriptRuntime => Self::TypescriptRuntime,
            RuntimeSiteKind::DartMirror => Self::DartMirror,
            RuntimeSiteKind::DartIsolate => Self::DartIsolate,
            RuntimeSiteKind::RustDispatch => Self::RustDispatch,
            RuntimeSiteKind::PythonImportSystem => Self::PythonImportSystem,
            RuntimeSiteKind::PythonWriter => Self::PythonWriter,
            RuntimeSiteKind::TypescriptOutsideScript => Self::TypescriptOutsideScript,
        }
    }
}

/// The written location and witness of one operation.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ReviewedSite {
    /// The repository path of the site.
    pub path: String,
    /// The reviewed operation and effect.
    pub witness: OperationWitness,
    /// The compiler or collector identity of the enclosing callable.
    pub caller: String,
}

/// A runtime operation measured at a site.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OperationWitness {
    /// One observed operation and its content anchor.
    ExactOperation {
        /// The content anchor.
        anchor: String,
        /// The digest of the normalized operation.
        digest: String,
    },
    /// One observed Python writer and the modules it names, if known.
    PythonWriter {
        /// The observed writer's content anchor.
        anchor: String,
        /// The token-normalized statement at the writer.
        statement: String,
        /// The sorted modules whose symbols the writer can change.
        modules: Vec<String>,
    },
}

// Contract witnesses deny unknown fields. Facts retain their own wire grammar.
impl From<&RuntimeWitness> for OperationWitness {
    fn from(witness: &RuntimeWitness) -> Self {
        match witness {
            RuntimeWitness::ExactOperation { anchor, digest } => Self::ExactOperation {
                anchor: anchor.clone(),
                digest: digest.clone(),
            },
            RuntimeWitness::PythonWriter {
                anchor,
                statement,
                modules,
            } => Self::PythonWriter {
                anchor: anchor.clone(),
                statement: statement.clone(),
                modules: modules.clone(),
            },
        }
    }
}

impl OperationWitness {
    /// The content key used to locate candidate observations.
    pub fn anchor(&self) -> &str {
        match self {
            Self::ExactOperation { anchor, .. } | Self::PythonWriter { anchor, .. } => anchor,
        }
    }
}

/// One operation or the complete set of operations of a measured class.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(untagged)]
pub enum ReviewScope {
    /// One exact operation (AD-2648).
    Single(ReviewedSite),
    /// Every operation of this class in one component.
    Class(WindowClass),
}

/// The collector cause eligible for a finite review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowCause {
    /// An escaped write on an unproved method receiver.
    OwnStateNotProven,
}

/// The complete sorted witnesses, never a selector for future operations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowClass {
    /// The exact owner in the confirmed model.
    pub component: String,
    /// The reason the collector withheld proof.
    pub cause: WindowCause,
    /// Every member in canonical order.
    pub sites: Vec<ReviewedSite>,
    /// Ambiguous anchors with their path, caller and witness, once per excluded site.
    pub excluded: Vec<ReviewedSite>,
    /// The digest of the covered and excluded witnesses.
    pub set_digest: String,
}

impl WindowClass {
    /// The Writer and the live proposal require the same exact, unique operations.
    pub fn reviewable(&self) -> bool {
        !self.component.trim().is_empty()
            && literal(&self.component)
            && !self.sites.is_empty()
            && self.sites.windows(2).all(|pair| pair[0] < pair[1])
            && self.excluded.is_sorted()
            && self.sites.iter().chain(&self.excluded).all(|site| {
                valid_site(site, WindowKind::PythonWriter)
                    && matches!(&site.witness, OperationWitness::PythonWriter {modules, ..} if modules.is_empty())
            })
    }

    fn digest_of(sites: &[ReviewedSite], excluded: &[ReviewedSite]) -> Option<String> {
        digest(serde_json::to_value((sites, excluded)).ok()?)
    }

    /// Bind the full observed class to a deterministic digest.
    pub fn own_state(
        component: String,
        sites: Vec<ReviewedSite>,
        excluded: Vec<ReviewedSite>,
    ) -> Option<Self> {
        let set_digest = Self::digest_of(&sites, &excluded)?;
        Some(Self {
            component,
            cause: WindowCause::OwnStateNotProven,
            sites,
            excluded,
            set_digest,
        })
    }
}

impl ReviewScope {
    /// All sites that the entry claims.
    pub(crate) fn sites(&self) -> &[ReviewedSite] {
        match self {
            Self::Single(site) => std::slice::from_ref(site),
            Self::Class(class) => &class.sites,
        }
    }
}

/// One reviewed decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowPattern {
    /// The unique contract item ID.
    pub(crate) id: ItemId,
    /// The ID this entry declares for the premise that it states.
    pub(crate) premise_id: ItemId,
    /// The kind of the operation.
    pub window_kind: WindowKind,
    /// The reviewed operation or class.
    pub site: ReviewScope,
    /// The role that made the decision.
    pub decided_by: DecidedBy,
    /// The reviewer who approved the decision.
    pub approved_by: String,
    /// The role that authored the decision.
    pub authored_by: DecidedBy,
    /// The premise, in words.
    pub rationale: String,
    /// The recorded digest of the entry and premise.
    pub entry_digest: String,
}

impl WindowPattern {
    /// The unique contract item ID.
    pub fn id(&self) -> &str {
        self.id.as_text()
    }

    /// The ID of the premise that this entry states.
    pub fn premise_id(&self) -> &str {
        self.premise_id.as_text()
    }

    /// Number of exact operations that must match this review.
    pub fn expected(&self) -> usize {
        self.site.sites().len()
    }

    /// Whether the entry and premise still match the recorded digest.
    pub fn digest_matches(&self) -> bool {
        self.digest().as_ref() == Some(&self.entry_digest)
    }

    pub(crate) fn digest(&self) -> Option<String> {
        let mut value = serde_json::to_value(self).ok()?;
        value.as_object_mut()?.remove("entry_digest");
        digest(value)
    }
}

fn digest(mut value: serde_json::Value) -> Option<String> {
    value.sort_all_objects();
    Some(
        ContractDigest::of_bytes(&serde_json::to_vec(&value).ok()?)
            .as_text()
            .to_owned(),
    )
}

pub(crate) fn read(raw: &Json, label: &str) -> Parsed<WindowPattern> {
    let document = value(raw).ok_or_else(|| invalid(format!("{label}: invalid window pattern")))?;
    let pattern: WindowPattern = serde_json::from_value(document).map_err(|why| {
        // Untagged alternatives discard the concrete witness error.
        let why = value(raw)
            .and_then(|mut entry| {
                let site = entry.get_mut("site")?.take();
                if site.get("sites").is_some() {
                    serde_json::from_value::<WindowClass>(site).err()
                } else {
                    serde_json::from_value::<ReviewedSite>(site).err()
                }
            })
            .unwrap_or(why);
        invalid(format!("{label}: {why}"))
    })?;
    let item = crate::read::object(raw, label)?;
    let _: ItemId = crate::read::nonempty_field(item, "id", label)?;
    let _: ItemId = crate::read::nonempty_field(item, "premise_id", label)?;
    let valid_scope = match &pattern.site {
        ReviewScope::Single(site) => {
            !pattern.approved_by.trim().is_empty() && valid_site(site, pattern.window_kind)
        }
        ReviewScope::Class(class) => {
            pattern.window_kind == WindowKind::PythonWriter
                && class.reviewable()
                && WindowClass::digest_of(&class.sites, &class.excluded).as_ref()
                    == Some(&class.set_digest)
        }
    };
    if !valid_scope || pattern.rationale.trim().is_empty() || !sha(&pattern.entry_digest) {
        return Err(invalid(format!(
            "{label}: window approval needs exact operations and approval metadata"
        )));
    }
    Ok(pattern)
}

fn value(raw: &Json) -> Option<serde_json::Value> {
    use serde_json::Value;
    Some(match raw {
        Json::Null => Value::Null,
        Json::Bool(value) => Value::Bool(*value),
        Json::Int(value) => i64::try_from(*value)
            .map(Value::from)
            .or_else(|_| u64::try_from(*value).map(Value::from))
            .ok()?,
        Json::Float => return None,
        Json::Text(value) => Value::String(value.clone()),
        Json::Array(items) => Value::Array(items.iter().map(value).collect::<Option<_>>()?),
        Json::Object(item) => Value::Object(
            crate::json::entries(item)
                .map(|(key, raw)| Some((key.to_owned(), value(raw)?)))
                .collect::<Option<_>>()?,
        ),
    })
}

fn valid_site(site: &ReviewedSite, kind: WindowKind) -> bool {
    if !exact_path(&site.path) {
        return false;
    }
    match (&site.witness, kind) {
        (
            OperationWitness::ExactOperation { anchor, digest },
            WindowKind::DynamicImport
            | WindowKind::PythonRuntime
            | WindowKind::TypescriptRuntime
            | WindowKind::DartMirror
            | WindowKind::DartIsolate
            | WindowKind::RustDispatch
            | WindowKind::PythonImportSystem
            | WindowKind::TypescriptOutsideScript,
        ) => sha(anchor) && sha(digest),
        (
            OperationWitness::PythonWriter {
                anchor,
                statement,
                modules,
            },
            WindowKind::PythonWriter,
        ) => {
            exact_module(&site.caller)
                && sha(anchor)
                && !statement.is_empty()
                && modules.iter().all(|module| exact_module(module))
                && modules.windows(2).all(|pair| pair[0] < pair[1])
        }
        _ => false,
    }
}

fn exact_module(name: &str) -> bool {
    literal(name) && dotted_name(name)
}

fn exact_path(path: &str) -> bool {
    literal(path) && normal_relative_path(path)
}

fn literal(text: &str) -> bool {
    !text.contains(['*', '?', '[', ']', '{', '}'])
}

fn sha(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(lower_hex)
}

fn lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

#[cfg(test)]
#[path = "../tests/unit/window_patterns_tests.rs"]
mod tests;
