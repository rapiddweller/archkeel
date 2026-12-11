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
type Named<'a> = (&'a Declaration, FactId, FileFact);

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
    let moved = moved_inputs(root, &document);
    if !moved.is_empty() {
        let reason = format!(
            "input_changed: a file changed while the TypeScript provider ran: {}",
            moved.join(", ")
        );
        note(
            reply,
            &format!("TypeScript declarations are not provided: {reason}"),
        );
        return;
    }
    let files: HashMap<String, FileFact> = reply
        .facts
        .files
        .iter()
        .map(|file| (file.rel_path.clone(), file.clone()))
        .collect();
    let (named, ids) = named_declarations(&document, &files);
    let mut unread = 0usize;
    let mut records = Vec::new();
    let mut evidence = Vec::new();
    for (declaration, id, file) in named {
        let place = declaration
            .alias_site
            .as_ref()
            .unwrap_or(&declaration.declaration);
        let evidence_id = cite(root, place, &mut evidence);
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
        for field in declaration.fields.iter().flatten() {
            let field_evidence = cite(root, &field.declaration, &mut evidence);
            records.push(field_record(
                (&file, &qualified, &id),
                field,
                field_evidence,
            ));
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
    publish(reply, records, evidence);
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
    files: &HashMap<String, FileFact>,
) -> (Vec<Named<'a>>, Links) {
    let mut ids: HashMap<(String, i64, String), FactId> = HashMap::new();
    let mut named: Vec<Named<'_>> = Vec::new();
    for declaration in &document.symbols {
        let Some(file) = files.get(&declaration.module) else {
            continue;
        };
        let qualified = format!("{}.{}", file.module.as_str(), declaration.name);
        let stated = declaration
            .alias_site
            .as_ref()
            .unwrap_or(&declaration.declaration);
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
    (named, ids)
}

/// Add the records and their evidence to the reply: one row for a place that an import cites.
fn publish(reply: &mut Reply, mut records: Vec<Record<SymbolFact>>, evidence: Vec<Evidence>) {
    records.sort_by(|left, right| left.id.cmp(&right.id));
    let known: std::collections::HashSet<String> = reply
        .facts
        .evidence
        .iter()
        .map(|row| row.id.as_str().to_owned())
        .collect();
    reply.facts.evidence.extend(
        evidence
            .into_iter()
            .filter(|row| !known.contains(row.id.as_str())),
    );
    match reply
        .facts
        .sections
        .iter_mut()
        .find(|section| matches!(section, Section::Symbols(_)))
    {
        Some(Section::Symbols(rows)) => *rows = records,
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
}

/// The files of the provider run whose bytes differ from the bytes that the core selected: the
/// facts of the provider hold only when it measured the same bytes that the core selected.
fn moved_inputs<'a>(root: &Path, document: &'a Document) -> Vec<&'a str> {
    document
        .inputs
        .iter()
        .filter(|input| {
            std::fs::read(root.join(&input.path))
                .map_or(true, |bytes| sha256_hex(&bytes) != input.sha256)
        })
        .map(|input| input.path.as_str())
        .collect()
}

/// Cite the line of `place` once: a second request for the same place adds no row.
fn cite(root: &Path, place: &Place, evidence: &mut Vec<Evidence>) -> EvidenceId {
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
    let id = cited.id.clone();
    if !evidence.iter().any(|known| known.id == cited.id) {
        evidence.push(cited);
    }
    id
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
            "the TypeScript declarations are those of TypeScript {} on Node {} (script {}, tsconfig {}){}",
            provider.typescript,
            provider.node,
            &provider.script_sha256[..12],
            &provider.tsconfig_sha256[..12],
            if gaps.is_empty() { String::new() } else { format!("; not stated: {}", gaps.join(", ")) }
        ),
    );
}

#[cfg(test)]
#[path = "typescript_declarations_tests.rs"]
mod tests;
