// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The closed declaration of a reviewed set of runtime windows (AD-1820).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::model::{ContractDigest, DecidedBy, ItemId};
use crate::names::dotted_name;
use crate::paths::normal_relative_path;
use crate::version::{supports, ContractVersion, Feature};

/// One kind of window. A kind without a live witness cannot be accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    /// A dynamic import with no proved fixed target.
    DynamicImport,
    /// A Python runtime effect.
    PythonRuntime,
    /// A TypeScript platform global read that an outside write can change.
    TypescriptPlatformGlobalRebinding,
    /// The inputs of a declared TypeScript Node launch, checked before preload discovery.
    TypescriptNodeLaunch,
    /// Another TypeScript runtime effect.
    TypescriptRuntime,
    /// A Dart mirror operation.
    DartMirror,
    /// A Dart isolate operation.
    DartIsolate,
    /// A Rust pair that can dispatch at runtime.
    RustDispatch,
}

/// The owner boundary of a pattern. Each member must also match by identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PatternBound {
    /// Exact module names, with no prefix matching.
    Modules(BTreeSet<String>),
    /// The ID of the one component that must own each member.
    Component(String),
}

/// The launch and names that a browser approval reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowserFacts {
    /// The repository path of the browser entry.
    pub entry: String,
    /// The reviewed inputs of the entry (path to SHA-256).
    pub inputs: BTreeMap<String, String>,
    /// Paths that must not shadow a reviewed launch input.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub absent_inputs: BTreeSet<String>,
    /// The digest of the scanned HTML inventory (paths and content).
    pub pages_digest: String,
    /// The closed set of browser globals.
    pub globals: BTreeSet<String>,
}

/// Exact input files of the supported Node launch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeLaunch {
    /// The repository path of the launch entry.
    pub entry: String,
    /// The reviewed input paths and their SHA-256 digests.
    pub inputs: BTreeMap<String, String>,
}

/// One scope per pattern, written as `bound` or `node_launch`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum PatternScope {
    /// Limit window members to their reviewed owners.
    Bound {
        /// The exact owner boundary.
        bound: PatternBound,
    },
    /// Limit preload discovery to the reviewed launch.
    NodeLaunch {
        /// The launch inputs.
        node_launch: NodeLaunch,
    },
}

/// Check the reviewed input digests against the current snapshot.
pub fn inputs_match(
    expected: &BTreeMap<String, String>,
    observed: &BTreeMap<String, Option<String>>,
) -> bool {
    expected
        .iter()
        .all(|(path, hash)| observed.get(path).and_then(Option::as_ref) == Some(hash))
}

/// Project the approved preload inputs of a root contract for the collection host.
pub fn approved_node_launch(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let contract = crate::contract::parse_file(bytes).ok()?;
    contract
        .declarations()
        .as_ref()?
        .window_patterns()
        .iter()
        .find_map(|pattern| match &pattern.scope {
            PatternScope::NodeLaunch { node_launch } => {
                pattern.is_approved().then(|| node_launch.inputs.clone())
            }
            PatternScope::Bound { .. } => None,
        })
}

/// The exact content anchors and current witness of one member.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternMember {
    /// The source module.
    pub module: String,
    /// The repository path of the site.
    pub path: String,
    /// The digest of the scope and syntax that identify the site.
    pub anchor: String,
    /// The digest of the typed effect facts.
    pub witness: String,
}

/// One reviewed decision about window members or a Node launch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPattern {
    /// The unique contract item ID.
    pub(crate) id: ItemId,
    /// The ID this entry declares for the premise that it states.
    pub(crate) premise_id: ItemId,
    /// The kind of all members.
    pub window_kind: WindowKind,
    /// The scope rejects any keys that the pattern does not consume.
    #[serde(flatten)]
    pub scope: PatternScope,
    /// The approved members.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<PatternMember>,
    /// Kind-specific facts for a platform global rebinding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<BrowserFacts>,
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

    /// An entry with edited content still parses, but cannot apply a premise.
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
    let value = crate::window_approval::value(raw)
        .ok_or_else(|| invalid(format!("{label}: invalid window pattern")))?;
    let pattern: WindowPattern =
        serde_json::from_value(value).map_err(|why| invalid(format!("{label}: {why}")))?;
    let item = crate::read::object(raw, label)?;
    let _: ItemId = crate::read::nonempty_field(item, "id", label)?;
    let _: ItemId = crate::read::nonempty_field(item, "premise_id", label)?;
    let unique: BTreeSet<_> = pattern
        .members
        .iter()
        .map(|m| (&m.module, &m.path, &m.anchor))
        .collect();
    if pattern.approved_by.trim().is_empty()
        || pattern.rationale.trim().is_empty()
        || !sha(&pattern.entry_digest)
        || unique.len() != pattern.members.len()
        || !pattern.members.iter().all(valid_member)
        || !valid_pattern(&pattern)
    {
        return Err(invalid(format!(
            "{label}: window pattern needs closed, unique facts and approval metadata"
        )));
    }
    Ok(pattern)
}

fn valid_pattern(pattern: &WindowPattern) -> bool {
    match (pattern.window_kind, &pattern.scope) {
        (WindowKind::TypescriptNodeLaunch, PatternScope::NodeLaunch { node_launch }) => {
            pattern.members.is_empty()
                && pattern.browser.is_none()
                && valid_inputs(&node_launch.entry, &node_launch.inputs)
        }
        (WindowKind::TypescriptNodeLaunch, PatternScope::Bound { .. })
        | (_, PatternScope::NodeLaunch { .. }) => false,
        (_, PatternScope::Bound { bound }) => {
            !pattern.members.is_empty()
                && valid_bound(bound, &pattern.members)
                && valid_browser(pattern)
        }
    }
}

fn valid_member(member: &PatternMember) -> bool {
    exact_module(&member.module)
        && exact_path(&member.path)
        && sha(&member.anchor)
        && sha(&member.witness)
}

fn valid_bound(bound: &PatternBound, members: &[PatternMember]) -> bool {
    match bound {
        PatternBound::Modules(modules) => {
            modules.iter().all(|module| exact_module(module))
                && members
                    .iter()
                    .all(|member| modules.contains(&member.module))
        }
        PatternBound::Component(id) => !id.trim().is_empty() && literal(id),
    }
}

fn valid_browser(pattern: &WindowPattern) -> bool {
    match (pattern.window_kind, &pattern.browser) {
        (WindowKind::TypescriptPlatformGlobalRebinding, Some(browser)) => {
            valid_inputs(&browser.entry, &browser.inputs)
                && browser
                    .absent_inputs
                    .iter()
                    .all(|path| exact_path(path) && !browser.inputs.contains_key(path))
                && sha(&browser.pages_digest)
                && !browser.globals.is_empty()
                && browser
                    .globals
                    .iter()
                    .all(|name| exact_module(name) && !name.contains('.'))
        }
        (WindowKind::TypescriptPlatformGlobalRebinding, None) | (_, Some(_)) => false,
        (_, None) => true,
    }
}

fn valid_inputs(entry: &str, inputs: &BTreeMap<String, String>) -> bool {
    exact_path(entry)
        && inputs.contains_key(entry)
        && inputs
            .iter()
            .all(|(path, digest)| exact_path(path) && sha(digest))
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
#[test]
fn the_same_form_reads_non_typescript_kinds() {
    use serde_json::json;

    for (word, kind) in [
        ("python_runtime", WindowKind::PythonRuntime),
        ("dart_mirror", WindowKind::DartMirror),
        ("rust_dispatch", WindowKind::RustDispatch),
    ] {
        let contract = json!({
            "schema_version": "3.25.0",
            "components": [],
            "rules": [],
            "declarations": {"window_patterns": [{
                "id": "P1", "premise_id": "CLAIM-1", "window_kind": word,
                "bound": {"modules": ["app.code"]},
                "members": [{"module": "app.code", "path": "src/code", "anchor": "1".repeat(64),
                    "witness": "2".repeat(64)}],
                "decided_by": "agent", "authored_by": "agent", "approved_by": "lead",
                "rationale": "The reviewed scope limits the effect.", "entry_digest": "0".repeat(64)
            }]}
        });
        let parsed = crate::contract::parse_file(contract.to_string().as_bytes())
            .expect("a typed window pattern");
        let patterns = parsed
            .declarations()
            .as_ref()
            .expect("declarations")
            .window_patterns();
        assert_eq!(patterns[0].window_kind, kind);
        assert_eq!(
            serde_json::to_value(&patterns[0]).expect("the written pattern"),
            contract["declarations"]["window_patterns"][0],
        );
        assert!(!patterns[0].is_approved());
    }
}

#[cfg(test)]
#[test]
fn a_pattern_requires_exactly_one_scope_and_no_unknown_fields() {
    use serde_json::json;

    let launch = json!({
        "id": "P1", "premise_id": "CLAIM-1", "window_kind": "typescript_node_launch",
        "node_launch": {"entry": "build.py", "inputs": {"build.py": "1".repeat(64)}},
        "decided_by": "agent", "authored_by": "agent", "approved_by": "lead",
        "rationale": "The reviewed launch limits preload discovery.", "entry_digest": "0".repeat(64)
    });
    let parse = |pattern: &serde_json::Value| {
        let contract = json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_patterns": [pattern]},
        });
        crate::contract::parse_file(contract.to_string().as_bytes())
    };
    assert!(parse(&launch).is_ok());

    let mut neither = launch.clone();
    neither.as_object_mut().unwrap().remove("node_launch");
    let mut both = launch.clone();
    both["bound"] = json!({"component": "A"});
    let mut extra = launch;
    extra["unexpected"] = json!(true);
    for pattern in [neither, both, extra] {
        assert!(parse(&pattern).is_err(), "{pattern}");
    }
}
