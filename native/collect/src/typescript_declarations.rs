// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration provider of a TypeScript project (AD-3420).
//!
//! The scanned repository only asks (`[scan] typescript_declarations = true`). The operator allows
//! the run with one process-environment switch (`ARCHKEEL_ALLOW_TYPESCRIPT=1`), as AD-1130 does for
//! the Rust compiler facts. The provider script runs the `typescript` package of the project with a
//! cleared environment, a timeout and an output limit. Its document is admitted as Facts symbol
//! records. What the compiler cannot prove stays a gap. Nothing is guessed.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::envelope::{Evidence, FileFact, Reply, SectionName};
use archkeel_facts::identity::{sha256_hex, stable_id, Part};
use archkeel_facts::ids::FactId;
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, SymbolCategory,
};
use archkeel_facts::{GapFact, Record, Section, SymbolFact};
use serde::Deserialize;
use serde_json::{json, Value};

/// The operator switch. The repository can not set it (AD-1130).
pub(crate) const ALLOW_TYPESCRIPT: &str = "ARCHKEEL_ALLOW_TYPESCRIPT";
const NOT_ALLOWED: &str = "TypeScript declarations not allowed by the operator";
const SCRIPT: &str = include_str!("../../typescript/provider/provider.cjs");

impl Ask {
    pub(crate) fn new(tsconfig: &str) -> Self {
        Self {
            tsconfig: tsconfig.to_owned(),
            timeout: Duration::from_secs(120),
            output_limit: 64 << 20,
        }
    }
}

pub(crate) fn allowed() -> bool {
    std::env::var_os(ALLOW_TYPESCRIPT).is_some_and(|value| value == "1")
}

/// What the repository asked and the limits of the run.
#[derive(Clone, Debug)]
pub(crate) struct Ask {
    pub tsconfig: String,
    pub timeout: Duration,
    pub output_limit: u64,
}

#[derive(Deserialize)]
struct Document {
    provider: Option<Provider>,
    #[serde(default)]
    inputs: Vec<Input>,
    #[serde(default)]
    symbols: Vec<Declaration>,
    #[serde(default)]
    gaps: Vec<ProviderGap>,
}

#[derive(Deserialize)]
struct Provider {
    typescript: String,
    node: String,
    script_sha256: String,
    tsconfig_sha256: String,
}

#[derive(Deserialize)]
struct Input {
    path: String,
    sha256: String,
}

#[derive(Clone, Deserialize)]
struct Place {
    file: String,
    line: i64,
}

#[derive(Deserialize)]
struct ProviderGap {
    cause: String,
    reason: String,
    at: Option<Place>,
}

#[derive(Deserialize)]
struct Param {
    name: String,
    written: Option<String>,
    shape: Option<Value>,
}

#[derive(Deserialize)]
struct Returns {
    written: Option<String>,
    shape: Option<Value>,
}

#[derive(Deserialize)]
struct Field {
    name: String,
    written: Option<String>,
}

#[derive(Deserialize)]
struct Declaration {
    module: String,
    kind: String,
    name: String,
    declared_name: String,
    declaration: Place,
    #[serde(default)]
    alias: bool,
    alias_site: Option<Place>,
    #[serde(rename = "async", default)]
    is_async: bool,
    #[serde(default)]
    parameters: Vec<Param>,
    returns: Option<Returns>,
    fields: Option<Vec<Field>>,
    written: Option<String>,
}

/// Run the provider once for this source identity and add its facts to the reply, or add the gap
/// that names why it did not run.
pub(crate) fn augment(reply: &mut Reply, root: &Path, ask: &Ask) {
    let document = if allowed() {
        run(root, ask)
    } else {
        Err(NOT_ALLOWED.to_owned())
    };
    match document {
        Ok(document) => admit(reply, root, document),
        Err(reason) => gap(reply, &reason),
    }
}

fn gap(reply: &mut Reply, reason: &str) {
    let (_, record) = Record::unknown_gap(reason, None, "", GapFact::collection(reason, ""));
    push_gap(reply, record);
}

fn push_gap(reply: &mut Reply, record: Record<GapFact>) {
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(rows) = section {
            if !rows.iter().any(|row| row.id == record.id) {
                rows.push(record);
            }
            return;
        }
    }
}

/// The first `node` of the `PATH` of this process, as an absolute path.
fn node() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|path| path.is_file())
}

fn run(root: &Path, ask: &Ask) -> Result<Document, String> {
    let node = node().ok_or("node is not on the PATH: TypeScript declarations are not provided")?;
    let script = std::env::temp_dir().join(format!(
        "archkeel-typescript-provider-{}.cjs",
        &sha256_hex(SCRIPT.as_bytes())[..16]
    ));
    if !script.is_file() {
        std::fs::write(&script, SCRIPT).map_err(|error| format!("provider script: {error}"))?;
    }
    let mut child = Command::new(node)
        .arg(&script)
        .arg("--tsconfig")
        .arg(root.join(&ask.tsconfig))
        .arg("--root")
        .arg(root)
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("provider did not start: {error}"))?;
    let mut stdout = child.stdout.take().ok_or("provider has no output")?;
    let limit = ask.output_limit;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = (&mut stdout).take(limit + 1).read_to_end(&mut bytes);
        (read, bytes)
    });
    let deadline = Instant::now() + ask.timeout;
    loop {
        if child
            .try_wait()
            .map_err(|error| format!("provider: {error}"))?
            .is_some()
        {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("the TypeScript provider timed out".to_owned());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (read, bytes) = reader.join().map_err(|_| "provider output thread failed")?;
    read.map_err(|error| format!("provider output: {error}"))?;
    if u64::try_from(bytes.len()).map_or(true, |size| size > limit) {
        return Err("the TypeScript provider output is over the limit".to_owned());
    }
    serde_json::from_slice(&bytes).map_err(|error| format!("provider output is not valid: {error}"))
}

/// The id of a declaration: its module, its qualified name and the place of its declaration.
fn identity(module: &str, qualified: &str, place: &Place) -> FactId {
    FactId::new(stable_id(
        "TSDEF",
        &[
            Part::Text(module),
            Part::Text(qualified),
            Part::Number(place.line),
            Part::Number(0),
        ],
    ))
}

fn admit(reply: &mut Reply, root: &Path, document: Document) {
    let Some(provider) = &document.provider else {
        for found in &document.gaps {
            gap(reply, &format!("{}: {}", found.cause, found.reason));
        }
        return;
    };
    // The facts of the provider hold only when it measured the same bytes that the core selected.
    let moved: Vec<&str> = document
        .inputs
        .iter()
        .filter(|input| {
            std::fs::read(root.join(&input.path))
                .map_or(true, |bytes| sha256_hex(&bytes) != input.sha256)
        })
        .map(|input| input.path.as_str())
        .collect();
    if !moved.is_empty() {
        gap(
            reply,
            &format!(
                "a file changed while the TypeScript provider ran: {}",
                moved.join(", ")
            ),
        );
        return;
    }
    let files: HashMap<String, FileFact> = reply
        .facts
        .files
        .iter()
        .map(|file| (file.rel_path.clone(), file.clone()))
        .collect();
    let mut ids: HashMap<(String, i64, String), FactId> = HashMap::new();
    let mut named: Vec<(&Declaration, FactId, FileFact)> = Vec::new();
    for declaration in &document.symbols {
        let Some(file) = files.get(&declaration.module) else {
            continue;
        };
        let qualified = format!("{}.{}", file.module.as_str(), declaration.name);
        let stated = declaration.alias_site.as_ref().unwrap_or(&declaration.declaration);
        let id = identity(file.module.as_str(), &qualified, stated);
        if !declaration.alias {
            ids.insert(
                (
                    declaration.declaration.file.clone(),
                    declaration.declaration.line,
                    declaration.declared_name.clone(),
                ),
                id.clone(),
            );
        }
        named.push((declaration, id, file.clone()));
    }
    let mut records = Vec::new();
    let mut evidence = Vec::new();
    for (declaration, id, file) in named {
        let place = declaration
            .alias_site
            .as_ref()
            .unwrap_or(&declaration.declaration);
        let text = std::fs::read_to_string(root.join(&place.file)).unwrap_or_default();
        let line = usize::try_from(place.line - 1)
            .ok()
            .and_then(|index| text.lines().nth(index))
            .unwrap_or("")
            .trim_end();
        let column = i64::try_from(line.len() - line.trim_start().len()).unwrap_or(0);
        let cited = Evidence::at(
            &place.file,
            place.line,
            place.line,
            column,
            line.trim_start(),
        );
        let evidence_id = cited.id.clone();
        if !evidence.iter().any(|known: &Evidence| known.id == cited.id) {
            evidence.push(cited);
        }
        let qualified = format!("{}.{}", file.module.as_str(), declaration.name);
        let header = Declared {
            module: file.module.clone(),
            package: file.package.clone(),
            name: declaration.name.clone(),
            qualified_name: qualified.clone(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: VisibilityDetail {
                basis: "declared".to_owned(),
                kind: "public".to_owned(),
                spelling: "export".to_owned(),
            },
        };
        let Some(data) = fact(declaration, header, &id, &evidence_id, &ids) else {
            continue;
        };
        records.push(Record {
            id,
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{qualified} declaration"),
            subjects: vec![qualified],
            evidence_ids: vec![evidence_id],
            fact_ids: Vec::new(),
            data,
        });
    }
    records.sort_by(|left, right| left.id.cmp(&right.id));
    reply.facts.evidence.extend(evidence);
    match reply
        .facts
        .sections
        .iter_mut()
        .find(|section| matches!(section, Section::Symbols(_)))
    {
        Some(Section::Symbols(rows)) => rows.extend(records),
        _ => reply.facts.sections.push(Section::Symbols(records)),
    }
    if !reply
        .facts
        .capabilities
        .sections
        .contains(&SectionName::Symbols)
    {
        reply.facts.capabilities.sections.push(SectionName::Symbols);
    }
    for found in &document.gaps {
        let reason = format!(
            "{} ({}) by TypeScript {}",
            found.reason, found.cause, provider.typescript
        );
        let at = found.at.as_ref().map(|place| place.file.as_str());
        let module = at
            .and_then(|path| files.get(path))
            .map_or(String::new(), |file| file.module.as_str().to_owned());
        let (_, record) = Record::unknown_gap(
            &reason,
            None,
            &module,
            GapFact::collection(&reason, &module),
        );
        push_gap(reply, record);
    }
    reply.facts.scope_premise = Some(format!(
        "the TypeScript declarations are those of TypeScript {} on Node {} (script {}, tsconfig {})",
        provider.typescript,
        provider.node,
        &provider.script_sha256[..12],
        &provider.tsconfig_sha256[..12]
    ));
}

/// A type shape of the provider with its definition places replaced by the ids of this scan. A
/// place that no declaration of the scan holds stays unproven.
fn linked(shape: &Value, ids: &HashMap<(String, i64, String), FactId>) -> Value {
    match shape {
        Value::Object(map) => {
            if let (Some(Value::String(binding)), Some(definition)) =
                (map.get("binding"), map.get("definition"))
            {
                if binding == "defined" {
                    let place = (
                        definition["file"].as_str().unwrap_or_default().to_owned(),
                        definition["line"].as_i64().unwrap_or(0),
                        map.get("target")
                            .and_then(Value::as_str)
                            .and_then(|target| target.rsplit('#').next())
                            .unwrap_or_default()
                            .to_owned(),
                    );
                    return match ids.get(&place) {
                        Some(id) => json!({
                            "binding": "defined",
                            "target": map["target"],
                            "definition_id": id.as_str(),
                        }),
                        None => json!({"binding": "unproven", "cause": "missing_definition"}),
                    };
                }
            }
            Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), linked(value, ids)))
                    .collect(),
            )
        }
        Value::Array(rows) => Value::Array(rows.iter().map(|row| linked(row, ids)).collect()),
        other => other.clone(),
    }
}

fn shape_of(
    value: &Option<Value>,
    ids: &HashMap<(String, i64, String), FactId>,
) -> Option<TypeShape> {
    value
        .as_ref()
        .and_then(|shape| serde_json::from_value(linked(shape, ids)).ok())
}

fn fact(
    declaration: &Declaration,
    header: Declared,
    id: &FactId,
    evidence: &archkeel_facts::ids::EvidenceId,
    ids: &HashMap<(String, i64, String), FactId>,
) -> Option<SymbolFact> {
    if declaration.alias {
        let mut value = ValueData::declared(header, None);
        value.alias = Some(format!(
            "{}#{}",
            declaration.declaration.file, declaration.declared_name
        ));
        return Some(SymbolFact::Alias(value));
    }
    match declaration.kind.as_str() {
        "function" => {
            let mut call = CallableData::declared(header, None);
            call.is_async = declaration.is_async.then_some(true);
            let returns = declaration.returns.as_ref();
            let written = declaration
                .parameters
                .iter()
                .all(|parameter| parameter.written.is_some())
                && returns.is_some_and(|found| found.written.is_some());
            // The text is complete only when each type is written: an inferred type is not shown.
            call.signature_complete = Some(written);
            call.parameters = declaration
                .parameters
                .iter()
                .map(|parameter| Parameter {
                    name: parameter.name.clone(),
                    kind: "positional".to_owned(),
                    annotation: parameter.written.clone(),
                    annotation_evidence_id: None,
                    position_evidence_id: None,
                    default: None,
                    default_known: true,
                    shape: shape_of(&parameter.shape, ids),
                })
                .collect();
            call.returns = returns.and_then(|found| found.written.clone());
            call.returns_shape = returns.and_then(|found| shape_of(&found.shape, ids));
            Some(SymbolFact::Function(call))
        }
        "interface" | "class" | "enum" => {
            let kind = match declaration.kind.as_str() {
                "interface" => ClassKind::Protocol,
                "enum" => ClassKind::Enum,
                _ => ClassKind::Class,
            };
            let visibility = header.visibility.clone();
            let mut class = ClassData::declared(header, kind);
            // Both receipts are partial: the fields are published as written declarations, not as
            // symbols, and the members of a class are not read in this step.
            let receipt = |kind, reason: &str| MemberInventory {
                definition_ids: Vec::new(),
                kind,
                reason: Some(reason.to_owned()),
                schema_version: "1.0.0".to_owned(),
                status: InventoryStatus::Partial,
            };
            class.member_inventories = vec![
                receipt(
                    MemberKind::Attribute,
                    "Fields are published as written declarations",
                ),
                receipt(MemberKind::Method, "Members of a class are not read"),
            ];
            class.attribute_declarations = declaration
                .fields
                .iter()
                .flatten()
                .map(|field| AttributeDeclaration {
                    annotation: field.written.clone(),
                    constant: Nullable::Absent,
                    decorator_evidence_ids: None,
                    decorators: None,
                    definition_id: id.clone(),
                    evidence_ids: vec![evidence.clone()],
                    inferred_builtin_type: None,
                    literal_value: None,
                    name: field.name.clone(),
                    is_static: None,
                    visibility: visibility.clone(),
                })
                .collect();
            Some(SymbolFact::Class(class))
        }
        "type_alias" => {
            let mut value = ValueData::declared(header, Some(SymbolCategory::TypeAlias));
            value.alias = declaration.written.clone();
            Some(SymbolFact::TypeAlias(value))
        }
        "const" => Some(SymbolFact::Constant(ValueData::declared(
            header,
            Some(SymbolCategory::Constant),
        ))),
        _ => None,
    }
}

#[cfg(test)]
#[path = "typescript_declarations_tests.rs"]
mod tests;
