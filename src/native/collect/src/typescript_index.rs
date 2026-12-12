// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve compiler locations once against the measured files. Only publish a whole document.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use archkeel_facts::data::{CallData, Declared};
use archkeel_facts::envelope::{Evidence, FileFact, Reply, SectionName};
use archkeel_facts::identity::{sha256_hex, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, ImportFact, IntoSection, Record, Section};

use crate::typescript_declarations_facts::{
    fact, field_record, identity, Call, Declaration, Document, Place, Provider,
};

pub(super) fn sources<'a>(
    root: &Path,
    document: &'a Document,
) -> Result<HashMap<&'a str, Vec<String>>, String> {
    let mut sources = HashMap::new();
    for input in &document.inputs {
        let path = root.join(&input.path);
        if !path.canonicalize().is_ok_and(|real| real.starts_with(root)) {
            return Err(format!("invalid TypeScript input: {}", input.path));
        }
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        if sha256_hex(&bytes) != input.sha256 {
            return Err(format!("input_changed: {}", input.path));
        }
        let text = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
        let lines = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::to_owned)
            .collect();
        if sources.insert(input.path.as_str(), lines).is_some() {
            return Err(format!("duplicate TypeScript input: {}", input.path));
        }
    }
    Ok(sources)
}

struct Citations<'a> {
    sources: HashMap<&'a str, Vec<String>>,
    rows: HashMap<EvidenceId, Evidence>,
}

impl Citations<'_> {
    fn cite(&mut self, place: &Place) -> Result<EvidenceId, String> {
        let lines = self
            .sources
            .get(place.file.as_str())
            .ok_or("unmeasured TypeScript source")?;
        let first = usize::try_from(place.line)
            .ok()
            .and_then(|n| n.checked_sub(1));
        let end = place.end_line.unwrap_or(place.line);
        let line = first
            .and_then(|n| lines.get(n))
            .ok_or_else(|| format!("invalid location {place:?}"))?;
        let column = match place.column {
            Some(column) => column,
            None => {
                i64::try_from(line.len() - line.trim_start().len()).map_err(|e| e.to_string())?
            }
        };
        if end < place.line
            || !usize::try_from(end).is_ok_and(|n| n <= lines.len())
            || !usize::try_from(column).is_ok_and(|n| line.is_char_boundary(n))
        {
            return Err(format!("invalid TypeScript span {place:?}"));
        }
        let row = Evidence::at(&place.file, place.line, end, column, line.trim());
        let id = row.id.clone();
        self.rows.entry(id.clone()).or_insert(row);
        Ok(id)
    }
}

struct Definition<'a> {
    declaration: &'a Declaration,
    file: &'a FileFact,
    id: FactId,
    qualified: String,
    parent: Option<usize>,
    methods: Vec<FactId>,
}

#[derive(Default)]
struct Definitions<'a> {
    rows: Vec<Definition<'a>>,
    locations: HashMap<&'a Place, usize>,
    shapes: HashMap<(String, i64, String), FactId>,
    names: HashMap<String, usize>,
    imports: HashMap<(&'a str, i64, &'a str), Option<&'a FactId>>,
}

impl<'a> Definitions<'a> {
    fn insert(
        &mut self,
        declaration: &'a Declaration,
        file: &'a FileFact,
        index: bool,
    ) -> Result<(), String> {
        let place = declaration
            .alias_site
            .as_ref()
            .unwrap_or(&declaration.declaration);
        if index
            && (place.file != file.rel_path
                || place.column.is_none()
                || place.end_line.is_none()
                || declaration.alias
                || declaration.exported.is_none()
                || declaration.is_test.is_none()
                || (declaration.kind == "method") != declaration.is_static.is_some())
        {
            return Err(format!("incomplete TypeScript declaration {place:?}"));
        }
        let parent = declaration
            .parent
            .as_ref()
            .map(|p| {
                self.locations
                    .get(p)
                    .copied()
                    .ok_or("unknown TypeScript parent")
            })
            .transpose()?;
        let owner = parent.map_or(file.module.as_str(), |n| self.rows[n].qualified.as_str());
        let qualified = format!("{owner}.{}", declaration.name);
        let id = identity(file.module.as_str(), &qualified, place);
        if !declaration.alias
            && place.column.is_some()
            && self.locations.insert(place, self.rows.len()).is_some()
        {
            return Err(format!("ambiguous TypeScript location {place:?}"));
        }
        if !declaration.alias {
            self.shapes.insert(
                (
                    place.file.clone(),
                    place.line,
                    declaration.declared_name.clone(),
                ),
                id.clone(),
            );
        }
        *self.names.entry(qualified.clone()).or_default() += 1;
        if let Some(owner) = parent {
            self.rows[owner].methods.push(id.clone());
        }
        self.rows.push(Definition {
            declaration,
            file,
            id,
            qualified,
            parent,
            methods: Vec::new(),
        });
        Ok(())
    }

    fn header(&self, row: &Definition<'_>) -> Declared {
        let owner = row.parent.map(|n| &self.rows[n]);
        let public = row.declaration.exported != Some(false);
        Declared {
            module: row.file.module.clone(),
            package: row.file.package.clone(),
            name: row.declaration.name.clone(),
            qualified_name: row.qualified.clone(),
            parent: owner.map(|o| o.qualified.clone()),
            lexical_parent_id: owner.map(|o| o.id.clone()),
            unique: self.names[&row.qualified] == 1,
            visibility: row.declaration.visibility.map_or_else(
                || VisibilityDetail {
                    basis: "declared".to_owned(),
                    kind: if public { "public" } else { "private" }.to_owned(),
                    spelling: if public { "export" } else { "" }.to_owned(),
                },
                |access| access.detail(),
            ),
        }
    }

    fn endpoint(&self, place: &Place) -> Result<&Definition<'a>, String> {
        self.locations
            .get(place)
            .map(|&n| &self.rows[n])
            .ok_or_else(|| format!("unknown TypeScript endpoint {place:?}"))
    }

    fn call(&self, call: &Call, citations: &mut Citations<'_>) -> Result<Record<CallFact>, String> {
        let source = self.endpoint(&call.caller)?;
        let target = call
            .target
            .as_ref()
            .map(|place| self.endpoint(place))
            .transpose()?;
        if call.site.file != call.caller.file
            || call.site.line < call.caller.line
            || call.site.end_line > call.caller.end_line
            || call.site.column.is_none()
            || call.site.end_line.is_none()
            || call.expression.is_empty()
        {
            return Err(format!("invalid compiler call site {:?}", call.site));
        }
        let evidence = citations.cite(&call.site)?;
        let mut data = CallData::new(
            call.expression.clone(),
            (source.file.module.clone(), source.qualified.clone()),
            if target.is_some() {
                Status::PartiallyResolved
            } else {
                Status::Unknown
            },
            target.iter().map(|row| row.qualified.clone()).collect(),
        );
        data.source_definition_id = Nullable::Value(source.id.clone());
        data.compiler_target = target.map(|row| row.id.clone());
        if target.is_none() {
            data.reason = Some("no unique compiler target in the index".to_owned());
        }
        let mut evidence_ids = vec![evidence.clone()];
        let mut fact_ids = Vec::new();
        if let Some(place) = &call.import_site {
            if place.file != call.caller.file {
                return Err("compiler import belongs to another file".to_owned());
            }
            evidence_ids.push(citations.cite(place)?);
            let key = (place.file.as_str(), place.line, call.expression.as_str());
            if let Some(Some(id)) = self.imports.get(&key) {
                fact_ids.push((*id).clone());
            }
        }
        Ok(Record {
            id: FactId::new(stable_id(
                "TSCALL",
                &[
                    Part::Text(source.id.as_str()),
                    Part::Text(evidence.as_str()),
                    Part::Text(&call.expression),
                ],
            )),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: call.expression.clone(),
            subjects: vec![source.qualified.clone()],
            evidence_ids,
            fact_ids,
            data: CallFact::Calls(data),
        })
    }
}

fn definitions<'a>(
    reply: &'a Reply,
    document: &'a Document,
    index: bool,
    citations: &Citations<'_>,
) -> Result<Definitions<'a>, String> {
    let files: HashMap<_, _> = reply
        .facts
        .files
        .iter()
        .map(|f| (f.rel_path.as_str(), f))
        .collect();
    if index {
        let digests: HashMap<_, _> = reply
            .facts
            .inputs
            .iter()
            .map(|i| (i.path.as_str(), i.digest.as_str()))
            .collect();
        for path in files.keys() {
            if !citations.sources.contains_key(path) {
                return Err(format!("missing compiler input: {path}"));
            }
        }
        for input in &document.inputs {
            if digests
                .get(input.path.as_str())
                .is_some_and(|&digest| digest != input.sha256)
            {
                return Err(format!("input_changed: {}", input.path));
            }
        }
    }
    let mut definitions = Definitions::default();
    if index {
        let sites: HashMap<_, _> = reply.facts.evidence.iter().map(|e| (&e.id, e)).collect();
        for row in reply
            .facts
            .sections
            .iter()
            .filter_map(ImportFact::records)
            .flatten()
        {
            let ImportFact::Import(import) = &row.data else {
                continue;
            };
            let Some(name) = import.binding.as_deref() else {
                continue;
            };
            if let Some(site) = row.evidence_ids.first().and_then(|id| sites.get(id)) {
                definitions
                    .imports
                    .entry((site.file.as_str(), site.line, name))
                    .and_modify(|id| *id = None)
                    .or_insert(Some(&row.id));
            }
        }
    }
    for declaration in &document.symbols {
        if let Some(file) = files.get(declaration.module.as_str()) {
            definitions.insert(declaration, file, index)?;
        } else if index {
            return Err(format!(
                "unselected TypeScript file: {}",
                declaration.module
            ));
        }
    }
    Ok(definitions)
}

pub(super) fn admit(
    reply: &mut Reply,
    root: &Path,
    document: &Document,
    index: bool,
) -> Result<(), String> {
    let problem = || {
        document
            .gaps
            .iter()
            .map(|g| format!("{}: {}", g.cause, g.reason))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let provider = document.provider.as_ref().ok_or_else(problem)?;
    if index != document.calls.is_some() {
        return Err(format!(
            "unexpected TypeScript call inventory: {}",
            problem()
        ));
    }
    let mut citations = Citations {
        sources: sources(root, document)?,
        rows: HashMap::new(),
    };
    let definitions = definitions(reply, document, index, &citations)?;
    let mut unread = 0;
    let mut symbols = Vec::new();
    for row in &definitions.rows {
        let declaration = row.declaration;
        let evidence = citations.cite(
            declaration
                .alias_site
                .as_ref()
                .unwrap_or(&declaration.declaration),
        )?;
        let data = fact(
            declaration,
            definitions.header(row),
            &evidence,
            &row.methods,
            &definitions.shapes,
            &mut unread,
        )
        .ok_or_else(|| format!("unknown TypeScript declaration {}", declaration.kind))?;
        for field in declaration.fields.iter().flatten() {
            symbols.push(field_record(
                (row.file, &row.qualified, &row.id),
                field,
                citations.cite(&field.declaration)?,
            ));
        }
        symbols.push(Record {
            id: row.id.clone(),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{} declaration", row.qualified),
            subjects: vec![row.qualified.clone()],
            evidence_ids: vec![evidence],
            fact_ids: Vec::new(),
            data,
        });
    }
    symbols.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(calls) = &document.calls {
        let mut rows = calls
            .iter()
            .map(|call| definitions.call(call, &mut citations))
            .collect::<Result<Vec<_>, _>>()?;
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        reply.facts.sections.push(Section::Calls(rows));
        reply.facts.capabilities.sections.push(SectionName::Calls);
    }
    reply.facts.sections.push(Section::Symbols(symbols));
    reply.facts.capabilities.sections.push(SectionName::Symbols);
    let known: HashSet<_> = reply
        .facts
        .evidence
        .iter()
        .map(|row| row.id.clone())
        .collect();
    let mut evidence: Vec<_> = citations
        .rows
        .into_values()
        .filter(|row| !known.contains(&row.id))
        .collect();
    evidence.sort_by(|a, b| a.id.cmp(&b.id));
    reply.facts.evidence.extend(evidence);
    if unread > 0 {
        note(
            reply,
            &format!(
                "typescript_shape_unread: {unread} written types could not be read as a shape"
            ),
        );
    }
    state_premise(reply, document, provider);
    Ok(())
}

/// State what the provider could not give, as part of the premise of the scan. A coverage gap is a
/// window and would change import verdicts that do not read declarations (AD-3420). The `unknowns`
/// reply of the Shared Query carries the premise.
pub(super) fn note(reply: &mut Reply, text: &str) {
    let premise = reply.facts.scope_premise.take().unwrap_or_default();
    reply.facts.scope_premise = Some(if premise.is_empty() {
        text.to_owned()
    } else {
        format!("{premise}; {text}")
    });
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
            provider.script_sha256.get(..12).unwrap_or(&provider.script_sha256),
            provider.tsconfig_sha256.get(..12).unwrap_or(&provider.tsconfig_sha256),
            if gaps.is_empty() { String::new() } else { format!("; not stated: {}", gaps.join(", ")) }
        ),
    );
}
