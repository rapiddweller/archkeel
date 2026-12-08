// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration of one reviewed runtime operation.

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::model::{ContractDigest, DecidedBy, ItemId};
use crate::names::dotted_name;
use crate::paths::normal_relative_path;
use crate::version::{supports, ContractVersion, Feature};

/// One kind of window. A kind without a live witness cannot be accepted.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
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

/// The written location and witness of one operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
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

impl OperationWitness {
    /// The content key used to locate candidate observations.
    pub fn anchor(&self) -> &str {
        match self {
            Self::ExactOperation { anchor, .. } | Self::PythonWriter { anchor, .. } => anchor,
        }
    }
}

/// One reviewed decision for an individual operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowPattern {
    /// The unique contract item ID.
    pub(crate) id: ItemId,
    /// The ID this entry declares for the premise that it states.
    pub(crate) premise_id: ItemId,
    /// The kind of the operation.
    pub window_kind: WindowKind,
    /// The one reviewed operation.
    pub site: ReviewedSite,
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

    /// Whether the entry and premise still match the recorded digest.
    pub fn digest_matches(&self) -> bool {
        let Ok(mut value) = serde_json::to_value(self) else {
            return false;
        };
        let Some(entry) = value.as_object_mut() else {
            return false;
        };
        entry.remove("entry_digest");
        value.sort_all_objects();
        serde_json::to_vec(&value)
            .is_ok_and(|bytes| ContractDigest::of_bytes(&bytes).as_text() == self.entry_digest)
    }
}

pub(crate) fn read(raw: &Json, label: &str, version: ContractVersion) -> Parsed<WindowPattern> {
    if !supports(version, Feature::WindowPatterns) {
        return Err(invalid(
            "window_patterns require contract schema_version 3.25.0",
        ));
    }
    let value = value(raw).ok_or_else(|| invalid(format!("{label}: invalid window pattern")))?;
    let pattern: WindowPattern =
        serde_json::from_value(value).map_err(|why| invalid(format!("{label}: {why}")))?;
    let item = crate::read::object(raw, label)?;
    let _: ItemId = crate::read::nonempty_field(item, "id", label)?;
    let _: ItemId = crate::read::nonempty_field(item, "premise_id", label)?;
    if pattern.approved_by.trim().is_empty()
        || pattern.rationale.trim().is_empty()
        || !sha(&pattern.entry_digest)
        || !valid_site(&pattern.site, pattern.window_kind)
    {
        return Err(invalid(format!(
            "{label}: window approval needs one exact operation and approval metadata"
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
mod refused_patterns {
    #[test]
    fn legacy_file_approval_is_refused() {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_approvals": [{"path": "outside/boot.js"}]}
        });
        let error = crate::contract::read_rules_and_declarations(contract.to_string().as_bytes())
            .expect_err("legacy file approvals must be refused");
        assert!(
            error.message.contains("window_approvals are retired"),
            "{}",
            error.message
        );
    }

    fn refused(kind: &str, message: &str) {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_patterns": [{
                "id": "P1", "premise_id": "CLAIM-1", "window_kind": kind,
                "bound": {"modules": ["app.code"]},
                "members": [{"module": "app.code", "path": "src/code", "anchor": "1".repeat(64),
                    "witness": "2".repeat(64)}],
                "decided_by": "agent", "authored_by": "agent", "approved_by": "lead",
                "rationale": "The reviewed scope limits the effect.", "entry_digest": "0".repeat(64)
            }]}
        });
        let error = crate::contract::read_rules_and_declarations(contract.to_string().as_bytes())
            .expect_err("the contract must be refused");
        assert!(error.message.contains(message), "{}", error.message);
    }

    macro_rules! case {
        ($name:ident, $kind:literal, $message:literal) => {
            #[test]
            fn $name() {
                refused($kind, $message);
            }
        };
    }

    case!(legacy_rust, "rust_dispatch", "unknown field `bound`");

    #[test]
    fn rust_signature_without_an_operation_is_refused() {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_patterns": [{
                "id": "P1", "premise_id": "P1", "window_kind": "rust_dispatch",
                "site": {
                    "path": "src/code.rs", "caller": "app::run",
                    "witness": {"rust_dispatch": {"operations": [{"kind": "fn_pointer", "signature": "fn()"}]}}
                },
                "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
                "rationale": "Review this call.", "entry_digest": "0".repeat(64)
            }]}
        });
        let error = crate::contract::read_rules_and_declarations(contract.to_string().as_bytes())
            .expect_err("a signature without an operation cannot be approved");
        assert!(
            error.message.contains("unknown variant `rust_dispatch`"),
            "{}",
            error.message
        );
    }
}

#[cfg(test)]
#[test]
fn two_patterns_cannot_approve_the_same_typed_site() {
    use serde_json::json;

    let pattern = json!({
        "id": "P1", "premise_id": "P", "window_kind": "python_import_system",
        "site": {
            "path": "tools/run.py", "caller": "run",
            "witness": {"exact_operation": {"anchor": "1".repeat(64), "digest": "2".repeat(64)}}
        },
        "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
        "rationale": "Review this operation.", "entry_digest": "0".repeat(64)
    });
    let mut second = pattern.clone();
    second["id"] = json!("P2");
    let contract = json!({
        "schema_version": "3.25.0", "components": [], "rules": [],
        "declarations": {"window_patterns": [pattern, second]}
    });
    assert!(crate::contract::read_rules_and_declarations(contract.to_string().as_bytes()).is_err());
}
