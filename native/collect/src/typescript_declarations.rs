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

use archkeel_facts::data::{Declared, GapEffect, ValueData};
use archkeel_facts::envelope::{Evidence, FileFact, Reply, SectionName};
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::ids::FactId;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{GapFact, Record, Section, SymbolFact};

use crate::typescript_declarations_facts::{fact, field_identity, identity, Declaration, Document};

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
pub(crate) fn augment(reply: &mut Reply, root: &Path, ask: &Ask) {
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
            let modules = every_module(reply);
            symbol_gap(reply, &reason, modules);
        }
    }
}

/// A gap that withholds the symbols of the named modules and nothing else (AD-564). It reaches the
/// queryable gaps, holds only the rules that read symbols, and leaves the import verdicts alone:
/// a gap that states no effect would leave the whole scope unknown.
fn symbol_gap(reply: &mut Reply, reason: &str, modules: Vec<ModuleName>) {
    let first = modules.first().map_or("", ModuleName::as_str).to_owned();
    let mut fact = GapFact::collection(reason, &first);
    if let GapFact::CollectionGap(data) = &mut fact {
        data.effect = Some(GapEffect::Symbols { modules });
    }
    let (_, record) = Record::unknown_gap(reason, None, &first, fact);
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(rows) = section {
            if !rows.iter().any(|row| row.id == record.id) {
                rows.push(record.clone());
            }
        }
    }
    // The store keeps `full_scope` for a gap that states the effect `Symbols`: the imports stay complete.
    if !reply
        .facts
        .coverage
        .gaps
        .iter()
        .any(|row| row.id == record.id)
    {
        reply.facts.coverage.gaps.push(record);
    }
}

/// Every module of the scan, in order, for a cause that leaves all symbols unknown.
fn every_module(reply: &Reply) -> Vec<ModuleName> {
    let mut modules: Vec<ModuleName> = reply
        .facts
        .files
        .iter()
        .map(|file| file.module.clone())
        .collect();
    modules.sort();
    modules.dedup();
    modules
}

/// State what the provider could not give, as part of the premise of the scan. A row in the
/// coverage gaps would make the import scope incomplete and could change a verdict that does not
/// depend on declarations (AD-3420); the symbols that it could not state say so themselves.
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
        let modules = every_module(reply);
        for cause in causes {
            symbol_gap(reply, &cause, modules.clone());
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
        let reason = format!(
            "input_changed: a file changed while the TypeScript provider ran: {}",
            moved.join(", ")
        );
        note(
            reply,
            &format!("TypeScript declarations are not provided: {reason}"),
        );
        let modules = every_module(reply);
        symbol_gap(reply, &reason, modules);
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
        let Some(data) = fact(declaration, header, &evidence_id, &ids) else {
            continue;
        };
        for field in declaration.fields.iter().flatten() {
            let at = &field.declaration;
            let field_text = std::fs::read_to_string(root.join(&at.file)).unwrap_or_default();
            let field_line = usize::try_from(at.line - 1)
                .ok()
                .and_then(|index| field_text.lines().nth(index))
                .unwrap_or("")
                .trim_end();
            let field_column =
                i64::try_from(field_line.len() - field_line.trim_start().len()).unwrap_or(0);
            let cited = Evidence::at(
                &at.file,
                at.line,
                at.line,
                field_column,
                field_line.trim_start(),
            );
            let field_evidence = cited.id.clone();
            if !evidence.iter().any(|known: &Evidence| known.id == cited.id) {
                evidence.push(cited);
            }
            let field_name = format!("{qualified}.{}", field.name);
            let mut value = ValueData::declared(
                Declared {
                    module: file.module.clone(),
                    package: file.package.clone(),
                    name: field.name.clone(),
                    qualified_name: field_name.clone(),
                    parent: Some(qualified.clone()),
                    lexical_parent_id: Some(id.clone()),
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
            records.push(Record {
                id: field_identity(file.module.as_str(), &qualified, field),
                evidence_class: EvidenceClass::Fact,
                area: Area::Source,
                title: format!("{field_name} declaration"),
                subjects: vec![field_name],
                evidence_ids: vec![field_evidence],
                fact_ids: Vec::new(),
                data: SymbolFact::Attribute(value),
            });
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
    records.sort_by(|left, right| left.id.cmp(&right.id));
    // The same place can already be cited by an import record: one evidence id, one record.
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
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for found in &document.gaps {
        *counts.entry(found.cause.as_str()).or_default() += 1;
        let modules = found
            .at
            .as_ref()
            .and_then(|at| files.get(&at.file))
            .map_or_else(|| every_module(reply), |file| vec![file.module.clone()]);
        let at = found
            .at
            .as_ref()
            .map_or(String::new(), |at| format!(" at {}:{}", at.file, at.line));
        symbol_gap(
            reply,
            &format!("{}: {}{at}", found.cause, found.reason),
            modules,
        );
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
        let modules = every_module(reply);
        symbol_gap(reply, &reason, modules);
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
