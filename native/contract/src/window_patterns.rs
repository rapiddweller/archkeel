// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The closed declaration of a reviewed set of runtime windows (AD-1820).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::model::{ContractDigest, DecidedBy, ItemId};
use crate::names::dotted_name;
use crate::paths::normal_relative_path;
use crate::version::{supports, ContractVersion, Feature};

/// One kind of window. A kind without a live witness cannot be accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    /// An outside TypeScript script that writes globals.
    TypescriptOutsideScript,
}

/// The owner boundary of a pattern. Each member must also match by identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PatternBound {
    /// Exact module names, with no prefix matching.
    Modules(BTreeSet<String>),
    /// The ID of the one component that must own each member.
    Component(String),
    /// Exact repository paths of outside scripts.
    Paths(BTreeSet<String>),
}

/// The exact content anchors and current witness of one member.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternMember {
    /// The source module.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// The repository path of the site.
    pub path: String,
    /// The digest of the scope and syntax that identify the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// The digest of the typed effect facts.
    pub witness: PatternWitness,
    /// The compiler or collector identity of the enclosing callable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
    /// The group approval accepts this many current sites with the same key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

/// A reviewed typed operation or an existing compiler witness.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PatternWitness {
    /// A legacy compiler witness.
    Rust(String),
    /// A typed runtime operation.
    Runtime(OperationWitness),
}

/// A runtime operation measured at a site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationWitness {
    /// A Python operation and its normalized statement.
    PythonOperation {
        /// The written operation.
        operation: String,
        /// The token-normalized expression.
        statement: String,
    },
    /// The sorted unique names written by an outside script.
    GlobalNames(Vec<String>),
    /// The compiler-observed indirect operations.
    RustDispatch {
        /// The compiler-observed operations.
        operations: Vec<RustOperation>,
    },
}

/// One indirect operation reported by the compiler.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RustOperation {
    /// A trait method call through a dynamic receiver.
    Virtual {
        /// The method's compiler path.
        method: String,
        /// The receiver type.
        receiver: String,
    },
    /// A call through a function pointer.
    FnPointer {
        /// The pointer type.
        signature: String,
    },
}

/// One reviewed decision with a finite list of sites.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowPattern {
    /// The unique contract item ID.
    pub(crate) id: ItemId,
    /// The ID this entry declares for the premise that it states.
    pub(crate) premise_id: ItemId,
    /// The kind of all members.
    pub window_kind: WindowKind,
    /// The exact owner boundary.
    pub bound: PatternBound,
    /// The approved members.
    pub members: Vec<PatternMember>,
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

    /// An entry with edited content still parses, but cannot close a window.
    pub fn is_approved(&self) -> bool {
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
    if matches!(
        pattern.window_kind,
        WindowKind::DynamicImport
            | WindowKind::PythonRuntime
            | WindowKind::TypescriptRuntime
            | WindowKind::DartMirror
            | WindowKind::DartIsolate
    ) {
        return Err(invalid(format!(
            "{label}: {:?} window patterns are not approvable without a typed witness producer",
            pattern.window_kind
        )));
    }
    if pattern
        .members
        .iter()
        .any(|member| matches!(&member.witness, PatternWitness::Rust(_)))
    {
        return Err(invalid(format!(
            "{label}: legacy window pattern witnesses are retired; use a reviewed typed witness and group count"
        )));
    }
    if pattern.window_kind == WindowKind::RustDispatch {
        return Err(invalid(format!(
            "{label}: Rust dispatch approval requires a target-bound witness, which is not supported"
        )));
    }
    let item = crate::read::object(raw, label)?;
    let _: ItemId = crate::read::nonempty_field(item, "id", label)?;
    let _: ItemId = crate::read::nonempty_field(item, "premise_id", label)?;
    let unique: BTreeSet<_> = pattern
        .members
        .iter()
        .map(|m| (&m.module, &m.path, &m.anchor, &m.witness, &m.caller))
        .collect();
    if pattern.approved_by.trim().is_empty()
        || pattern.rationale.trim().is_empty()
        || !sha(&pattern.entry_digest)
        || unique.is_empty()
        || unique.len() != pattern.members.len()
        || !pattern
            .members
            .iter()
            .all(|member| valid_member(member, pattern.window_kind))
        || !valid_bound(&pattern.bound, &pattern.members)
    {
        return Err(invalid(format!(
            "{label}: window pattern needs closed, unique facts and approval metadata"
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

fn valid_member(member: &PatternMember, kind: WindowKind) -> bool {
    let identity = match (&member.witness, kind) {
        (
            PatternWitness::Runtime(OperationWitness::PythonOperation {
                operation,
                statement,
            }),
            WindowKind::PythonImportSystem,
        ) => {
            member.module.is_none()
                && member.anchor.is_none()
                && member.caller.is_some()
                && member.count.is_some_and(|count| count > 0)
                && !operation.is_empty()
                && !statement.is_empty()
        }
        (
            PatternWitness::Runtime(OperationWitness::GlobalNames(names)),
            WindowKind::TypescriptOutsideScript,
        ) => {
            member.module.is_none()
                && member.anchor.is_none()
                && member.caller.is_some()
                && member.count.is_some_and(|count| count > 0)
                && !names.is_empty()
                && names.iter().all(|name| !name.is_empty())
                && names.windows(2).all(|pair| pair[0] < pair[1])
        }
        (
            PatternWitness::Runtime(OperationWitness::RustDispatch { operations }),
            WindowKind::RustDispatch,
        ) => {
            member.module.as_deref().is_some_and(exact_module)
                && member.anchor.is_none()
                && member
                    .caller
                    .as_deref()
                    .is_some_and(|caller| !caller.is_empty())
                && member.count.is_some_and(|count| count > 0)
                && !operations.is_empty()
                && operations.windows(2).all(|pair| pair[0] < pair[1])
        }
        _ => false,
    };
    identity && exact_path(&member.path)
}

fn valid_bound(bound: &PatternBound, members: &[PatternMember]) -> bool {
    match bound {
        PatternBound::Modules(modules) => {
            modules.iter().all(|module| exact_module(module))
                && members.iter().all(|member| {
                    member
                        .module
                        .as_ref()
                        .is_some_and(|module| modules.contains(module))
                })
        }
        PatternBound::Component(id) => {
            !id.trim().is_empty()
                && literal(id)
                && members.iter().all(|member| member.module.is_some())
        }
        PatternBound::Paths(paths) => {
            paths.iter().all(|path| exact_path(path))
                && members
                    .iter()
                    .all(|member| member.module.is_none() && paths.contains(&member.path))
        }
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
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod refused_patterns {
    #[test]
    fn legacy_file_approval_is_refused() {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_approvals": [{"path": "outside/boot.js"}]}
        });
        let error = crate::contract::parse_file(contract.to_string().as_bytes())
            .err()
            .expect("legacy file approvals must be refused");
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
        let error = crate::contract::parse_file(contract.to_string().as_bytes())
            .err()
            .expect("the contract must be refused");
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

    case!(dynamic_import, "dynamic_import", "not approvable");
    case!(python_runtime, "python_runtime", "not approvable");
    case!(typescript_runtime, "typescript_runtime", "not approvable");
    case!(dart_mirror, "dart_mirror", "not approvable");
    case!(dart_isolate, "dart_isolate", "not approvable");
    case!(
        legacy_rust,
        "rust_dispatch",
        "legacy window pattern witnesses are retired"
    );

    #[test]
    fn rust_signature_without_target_is_refused() {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_patterns": [{
                "id": "P1", "premise_id": "P1", "window_kind": "rust_dispatch",
                "bound": {"modules": ["app.code"]},
                "members": [{
                    "module": "app.code", "path": "src/code.rs", "caller": "app::run",
                    "witness": {"rust_dispatch": {"operations": [{"kind": "fn_pointer", "signature": "fn()"}]}},
                    "count": 1
                }],
                "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
                "rationale": "Review this call.", "entry_digest": "0".repeat(64)
            }]}
        });
        let error = crate::contract::parse_file(contract.to_string().as_bytes())
            .err()
            .expect("an unbounded target cannot be approved");
        assert!(
            error.message.contains("target-bound witness"),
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
        "bound": {"paths": ["tools/run.py"]},
        "members": [{
            "path": "tools/run.py", "caller": "run",
            "witness": {"python_operation": {"operation": "sys.path.append", "statement": "append"}},
            "count": 1
        }],
        "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
        "rationale": "Review this operation.", "entry_digest": "0".repeat(64)
    });
    let mut second = pattern.clone();
    second["id"] = json!("P2");
    let contract = json!({
        "schema_version": "3.25.0", "components": [], "rules": [],
        "declarations": {"window_patterns": [pattern, second]}
    });
    assert!(crate::contract::parse_file(contract.to_string().as_bytes()).is_err());
}
