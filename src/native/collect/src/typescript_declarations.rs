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

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use archkeel_facts::data::{Declared, ValueData};
use archkeel_facts::envelope::{Evidence, FileFact, Reply, SectionName};
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{Record, Section, SymbolFact};

use crate::typescript_declarations_facts::{
    fact, field_identity, identity, Declaration, Document, Field, Place, Provider,
};

/// The operator switch. The repository can not set it (AD-1130).
pub(crate) const ALLOW_TYPESCRIPT: &str = "ARCHKEEL_ALLOW_TYPESCRIPT";
const NOT_ALLOWED: &str = "not_allowed: TypeScript declarations not allowed by the operator";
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

/// Run the provider once for this source identity and add its facts to the reply, or add the gap
/// that names why it did not run.
///
/// AD-3420: when `typescript_declarations = true` opts into the compiler provider, declaration
/// facts have one authority, so pre-populated syntactic Tree-sitter symbols are cleared first
/// and never leak alongside or fall back when the provider is disabled or missing.
pub(crate) fn augment(reply: &mut Reply, root: &Path, ask: &Ask) {
    clear_symbols(reply);
    let document = if allowed() {
        run(root, ask)
    } else {
        Err(NOT_ALLOWED.to_owned())
    };
    match document {
        Ok(document) => admit(reply, root, document),
        Err(reason) => {
            note(
                reply,
                &format!("TypeScript declarations are not provided: {reason}"),
            );
        }
    }
}

fn clear_symbols(reply: &mut Reply) {
    reply
        .facts
        .sections
        .retain(|section| !matches!(section, Section::Symbols(_)));
    reply
        .facts
        .capabilities
        .sections
        .retain(|section| *section != SectionName::Symbols);
}

/// State what the provider could not give, as part of the premise of the scan. A coverage gap is a
/// window and would change import verdicts that do not read declarations (AD-3420). The `unknowns`
/// reply of the Shared Query carries the premise.
fn note(reply: &mut Reply, text: &str) {
    let premise = reply.facts.scope_premise.take().unwrap_or_default();
    reply.facts.scope_premise = Some(if premise.is_empty() {
        text.to_owned()
    } else {
        format!("{premise}; {text}")
    });
}

/// The first `node` of the `PATH` of this process, as an absolute path.
fn node() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|path| path.is_file())
}

/// A new directory that only this user can open. The name is never reused and the create call
/// fails if it exists, so no other local user can plant the script that `node` runs (AD-3420).
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn create() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "archkeel-typescript-{}-{nanos}",
            std::process::id()
        ));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .create(&path)
            .map_err(|error| format!("provider_failed: private directory: {error}"))?;
        Ok(Self(path))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(root: &Path, ask: &Ask) -> Result<Document, String> {
    let node = node().ok_or("node_not_found: node is not on the PATH")?;
    let dir = PrivateDir::create()?;
    let script = dir.0.join("provider.cjs");
    std::fs::write(&script, SCRIPT)
        .map_err(|error| format!("provider_failed: provider script: {error}"))?;
    let mut child = Command::new(node)
        .arg(&script)
        .arg("--tsconfig")
        .arg(root.join(&ask.tsconfig))
        .arg("--root")
        .arg(root)
        .arg("--diagnostics")
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("provider_failed: provider did not start: {error}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("provider_failed: provider has no output")?;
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
            return Err("provider_timeout: the TypeScript provider timed out".to_owned());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (read, bytes) = reader.join().map_err(|_| "provider output thread failed")?;
    read.map_err(|error| format!("provider output: {error}"))?;
    if u64::try_from(bytes.len()).map_or(true, |size| size > limit) {
        return Err(
            "provider_output_limit: the TypeScript provider output is over the limit".to_owned(),
        );
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("provider_failed: provider output is not valid: {error}"))
}

type Links = HashMap<(String, i64, String), FactId>;
type Named<'a> = (&'a Declaration, FactId, &'a FileFact);

fn admit(reply: &mut Reply, root: &Path, document: Document) {
    let Some(provider) = &document.provider else {
        let causes: Vec<_> = document
            .gaps
            .iter()
            .map(|found| format!("{}: {}", found.cause, found.reason))
            .collect();
        note(
            reply,
            &format!(
                "TypeScript declarations are not provided: {}",
                causes.join("; ")
            ),
        );
        return;
    };
    let (named, ids) = named_declarations(&document, &reply.facts.files);
    let evidence = match citations(root, &document, &named, reply) {
        Ok(rows) => rows,
        Err(reason) => {
            note(
                reply,
                &format!("TypeScript declarations are not provided: {reason}"),
            );
            return;
        }
    };
    let cite = |place: &Place| evidence[&(place.file.as_str(), place.line)].id.clone();
    let mut unread = 0usize;
    let mut records = Vec::new();
    for (declaration, id, file) in named {
        let place = declaration.stated();
        let evidence_id = cite(place);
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
        let Some(data) = fact(declaration, header, &evidence_id, &ids, &mut unread) else {
            continue;
        };
        for field in declaration.local_fields() {
            let field_evidence = cite(&field.declaration);
            records.push(field_record((file, &qualified, &id), field, field_evidence));
        }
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
    publish(reply, records, evidence.into_values());
    if unread > 0 {
        note(
            reply,
            &format!(
                "typescript_shape_unread: {unread} written types could not be read as a shape"
            ),
        );
    }
    state_premise(reply, &document, provider);
}

/// Each declaration in a file that the scan holds, with its fact id, and the id of each
/// definition place: the links of the written types read the second table.
fn named_declarations<'a>(
    document: &'a Document,
    files: &'a [FileFact],
) -> (Vec<Named<'a>>, Links) {
    let files: HashMap<_, _> = files.iter().map(|f| (f.rel_path.as_str(), f)).collect();
    let mut ids = Links::new();
    let mut named: Vec<Named<'_>> = Vec::new();
    for declaration in &document.symbols {
        let Some(&file) = files.get(declaration.module.as_str()) else {
            continue;
        };
        let qualified = format!("{}.{}", file.module.as_str(), declaration.name);
        let stated = declaration.stated();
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
        named.push((declaration, id, file));
    }
    (named, ids)
}

/// Add the records and their evidence to the reply: one row for a place that an import cites.
fn publish(
    reply: &mut Reply,
    mut records: Vec<Record<SymbolFact>>,
    evidence: impl Iterator<Item = Evidence>,
) {
    records.sort_by(|left, right| left.id.cmp(&right.id));
    let known: HashSet<_> = reply
        .facts
        .evidence
        .iter()
        .map(|row| row.id.clone())
        .collect();
    reply
        .facts
        .evidence
        .extend(evidence.filter(|row| !known.contains(&row.id)));
    reply.facts.sections.push(Section::Symbols(records));
    reply.facts.capabilities.sections.push(SectionName::Symbols);
}

/// Keep only cited lines from the bytes that passed both digest checks.
fn citations<'a>(
    root: &Path,
    document: &'a Document,
    named: &[Named<'_>],
    reply: &Reply,
) -> Result<BTreeMap<(&'a str, i64), Evidence>, String> {
    let scanned: HashMap<_, _> = reply
        .facts
        .inputs
        .iter()
        .map(|input| (input.path.as_str(), &input.digest))
        .collect();
    let mut needed = BTreeMap::new();
    for (symbol, _, _) in named {
        if symbol.alias != symbol.alias_site.is_some() {
            return Err(format!("invalid_alias: {}", symbol.module));
        }
        for place in symbol.places() {
            if place.file != symbol.module || !scanned.contains_key(place.file.as_str()) {
                return Err(format!("unmeasured_input: {}:{}", place.file, place.line));
            }
            needed
                .entry(place.file.as_str())
                .or_insert_with(HashSet::new)
                .insert(place.line);
        }
    }
    let mut rows = BTreeMap::new();
    for input in &document.inputs {
        let path = input.path.as_str();
        let bytes = std::fs::read(root.join(path))
            .map_err(|error| format!("input_changed: {path}: {error}"))?;
        if scanned
            .get(path)
            .is_some_and(|digest| **digest != input.sha256)
            || sha256_hex(&bytes) != input.sha256
        {
            return Err(format!("input_changed: {path}"));
        }
        let Some(mut lines) = needed.remove(path) else {
            continue;
        };
        let text = input.source(bytes)?;
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        for (index, line) in text.split(['\n', '\r', '\u{2028}', '\u{2029}']).enumerate() {
            let number =
                i64::try_from(index + 1).map_err(|_| format!("invalid_location: {path}"))?;
            if !lines.remove(&number) {
                continue;
            }
            let excerpt = line.trim();
            let invalid = || format!("invalid_location: {path}:{number}");
            if excerpt.is_empty() {
                return Err(invalid());
            }
            let column =
                i64::try_from(line.len() - line.trim_start().len()).map_err(|_| invalid())?;
            rows.insert(
                (path, number),
                Evidence::at(path, number, number, column, excerpt),
            );
            if lines.is_empty() {
                break;
            }
        }
        if let Some(number) = lines.iter().min() {
            return Err(format!("invalid_location: {path}:{number}"));
        }
    }
    if let Some(path) = needed.keys().next() {
        return Err(format!("unmeasured_input: {path}"));
    }
    Ok(rows)
}

/// The attribute record of one interface field.
fn field_record(
    (file, qualified, owner): (&FileFact, &str, &FactId),
    field: &Field,
    evidence_id: EvidenceId,
) -> Record<SymbolFact> {
    let field_name = format!("{qualified}.{}", field.name);
    let mut value = ValueData::declared(
        Declared {
            module: file.module.clone(),
            package: file.package.clone(),
            name: field.name.clone(),
            qualified_name: field_name.clone(),
            parent: Some(qualified.to_owned()),
            lexical_parent_id: Some(owner.clone()),
            unique: true,
            visibility: VisibilityDetail {
                basis: "declared".to_owned(),
                kind: "public".to_owned(),
                spelling: "export".to_owned(),
            },
        },
        None,
    );
    value.annotation = field
        .written
        .clone()
        .map_or(Nullable::Null, Nullable::Value);
    Record {
        id: field_identity(file.module.as_str(), qualified, field),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: format!("{field_name} declaration"),
        subjects: vec![field_name],
        evidence_ids: vec![evidence_id],
        fact_ids: Vec::new(),
        data: SymbolFact::Attribute(value),
    }
}

/// State what the run measured and what it could not state, in the premise of the scan.
fn state_premise(reply: &mut Reply, document: &Document, provider: &Provider) {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for found in &document.gaps {
        *counts.entry(found.cause.as_str()).or_default() += 1;
    }
    if let Some(diagnostics) = provider
        .diagnostics
        .as_ref()
        .filter(|found| !found.is_empty())
    {
        let mut ranked: Vec<_> = diagnostics.iter().collect();
        ranked.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
        let total: u64 = diagnostics.values().sum();
        let top: Vec<String> = ranked
            .iter()
            .take(5)
            .map(|(code, n)| format!("{code} x{n}"))
            .collect();
        let reason = format!(
            "typescript_diagnostics: the project does not type-check: {total} diagnostics ({})",
            top.join(", ")
        );
        note(reply, &reason);
    }
    let gaps: Vec<String> = counts
        .iter()
        .map(|(cause, n)| format!("{n} {cause}"))
        .collect();
    note(
        reply,
        &format!(
            "the TypeScript declarations are those of TypeScript {} on Node {} (script {:.12}, tsconfig {:.12}){}",
            provider.typescript,
            provider.node,
            provider.script_sha256,
            provider.tsconfig_sha256,
            if gaps.is_empty() { String::new() } else { format!("; not stated: {}", gaps.join(", ")) }
        ),
    );
}

#[cfg(test)]
#[path = "typescript_declarations_tests.rs"]
mod tests;
