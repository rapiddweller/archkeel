// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve compiler locations once against the measured files. Only publish a whole document.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallData, Declared};
use archkeel_facts::envelope::{Evidence, Facts, FileFact, Reply, SectionName};
use archkeel_facts::identity::{Part, stable_id};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::limitation::{Cause, Limitation, TypescriptCause};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, ImportFact, IntoSection, Record, Section};

use super::facts::{Shapes, fact, field_record, identity};
use super::model::{Call, Citation, Declaration, Declarations, Record as Kind};
use crate::compiler::{Document, Provider};
use crate::records::Place;

struct Citations {
    sources: HashMap<String, Vec<String>>,
    rows: HashMap<EvidenceId, Evidence>,
}

impl Citations {
    fn cite(&mut self, place: &Citation) -> Result<EvidenceId, String> {
        self.location(place.file(), place.line(), place.span())
    }

    fn site(&mut self, place: &Place) -> Result<EvidenceId, String> {
        self.location(&place.file, place.line, Some(place))
    }

    fn location(
        &mut self,
        file: &str,
        start: i64,
        span: Option<&Place>,
    ) -> Result<EvidenceId, String> {
        let lines = self
            .sources
            .get(file)
            .ok_or("unmeasured TypeScript source")?;
        let first = usize::try_from(start).ok().and_then(|n| n.checked_sub(1));
        let end = span.map_or(start, |p| p.end_line);
        let line = first
            .and_then(|n| lines.get(n))
            .ok_or_else(|| format!("invalid location {file}:{start}"))?;
        let column = match span {
            Some(p) => p.column,
            None => {
                i64::try_from(line.len() - line.trim_start().len()).map_err(|e| e.to_string())?
            }
        };
        if end < start
            || !usize::try_from(end).is_ok_and(|n| n <= lines.len())
            || !usize::try_from(column).is_ok_and(|n| line.is_char_boundary(n))
        {
            return Err(format!(
                "invalid TypeScript span {file}:{start}:{column}-{end}"
            ));
        }
        // Keep `line` untrimmed so the byte `column` aligns with the diagnostic window.
        let anchor = usize::try_from(column).unwrap_or(0);
        let row = Evidence::diagnostic(file, start, end, column, line, anchor);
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
    files: HashMap<&'a str, &'a FileFact>,
    rows: Vec<Definition<'a>>,
    locations: HashMap<&'a Place, usize>,
    shapes: Shapes,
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
        let place = declaration.stated();
        if index
            && (place.file() != file.rel_path
                || place.span().is_none()
                || declaration.alias
                || declaration.is_test.is_none()
                || matches!(declaration.record, Kind::Method(_)) != declaration.is_static.is_some())
        {
            return Err(format!("incomplete TypeScript declaration {place:?}"));
        }
        let parent = declaration
            .parent
            .as_ref()
            .map(|p| {
                self.locations
                    .get(p.span().ok_or("incomplete TypeScript parent")?)
                    .copied()
                    .ok_or("unknown TypeScript parent")
            })
            .transpose()?;
        let owner = parent.map_or(file.module.as_str(), |n| self.rows[n].qualified.as_str());
        let qualified = format!("{owner}.{}", declaration.name);
        let id = identity(file.module.as_str(), &qualified, place);
        if !declaration.alias
            && let Some(span) = place.span()
            && self.locations.insert(span, self.rows.len()).is_some()
        {
            return Err(format!("ambiguous TypeScript location {place:?}"));
        }
        if !declaration.alias {
            self.shapes
                .entry((
                    place.file().to_owned(),
                    place.line(),
                    declaration.declared_name.clone(),
                ))
                .and_modify(|held| *held = None)
                .or_insert_with(|| Some(id.clone()));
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
        let public = row.declaration.exported;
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

    fn call(&self, call: &Call, citations: &mut Citations) -> Result<Record<CallFact>, String> {
        // A file that runs a call as it loads is the caller by its module name, as in Python.
        let source = call
            .caller
            .as_ref()
            .map(|at| self.endpoint(at))
            .transpose()?;
        let target = call
            .target
            .as_ref()
            .map(|place| self.endpoint(place))
            .transpose()?;
        let file = self
            .files
            .get(call.site.file.as_str())
            .ok_or_else(|| format!("unselected TypeScript call site {:?}", call.site))?;
        if call.caller.as_ref().is_some_and(|caller| {
            call.site.file != caller.file
                || call.site.line < caller.line
                || call.site.end_line > caller.end_line
        }) || call.expression.is_empty()
        {
            return Err(format!("invalid compiler call site {:?}", call.site));
        }
        let scope = source.map_or_else(
            || file.module.as_str().to_owned(),
            |row| row.qualified.clone(),
        );
        let evidence = citations.site(&call.site)?;
        let mut data = CallData::new(
            call.expression.clone(),
            (file.module.clone(), scope.clone()),
            if target.is_some() {
                Status::PartiallyResolved
            } else {
                Status::Unknown
            },
            target.iter().map(|row| row.qualified.clone()).collect(),
        );
        if let Some(row) = source {
            data.source_definition_id = Nullable::Value(row.id.clone());
        }
        data.compiler_target = target.map(|row| row.id.clone());
        data.reason = call.unresolved.map(|cause| cause.reason().to_owned());
        let mut evidence_ids = vec![evidence.clone()];
        let mut fact_ids = Vec::new();
        if let Some(place) = &call.import_site {
            if place.file != call.site.file {
                return Err("compiler import belongs to another file".to_owned());
            }
            evidence_ids.push(citations.site(place)?);
            let key = (place.file.as_str(), place.line, call.expression.as_str());
            if let Some(Some(id)) = self.imports.get(&key) {
                fact_ids.push((*id).clone());
            }
        }
        Ok(Record {
            id: FactId::new(stable_id(
                "TSCALL",
                &[
                    Part::Text(source.map_or(scope.as_str(), |row| row.id.as_str())),
                    Part::Text(evidence.as_str()),
                    Part::Text(&call.expression),
                ],
            )),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: call.expression.clone(),
            subjects: vec![scope],
            evidence_ids,
            fact_ids,
            data: CallFact::Calls(data),
        })
    }
}

fn definitions<'a>(
    facts: &'a Facts,
    document: &'a Declarations,
    index: bool,
) -> Result<Definitions<'a>, String> {
    let mut definitions = Definitions {
        files: facts
            .files
            .iter()
            .map(|f| (f.rel_path.as_str(), f))
            .collect(),
        ..Definitions::default()
    };
    if index {
        let sites: HashMap<_, _> = facts.evidence.iter().map(|e| (&e.id, e)).collect();
        for row in facts
            .sections
            .iter()
            .filter_map(ImportFact::records)
            .flatten()
        {
            let ImportFact::Import(import) = row.payload() else {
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
                    .or_insert(Some(row.fact_id()));
            }
        }
    }
    for declaration in &document.symbols {
        if let Some(file) = definitions.files.get(declaration.module.as_str()).copied() {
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

impl Document {
    pub(crate) fn admit(
        &self,
        reply: &mut Reply,
        sources: HashMap<String, Vec<String>>,
        index: bool,
    ) -> Result<(), String> {
        let document = &self.facts;
        if index != document.calls.is_some() {
            let problem = document
                .gaps
                .iter()
                .map(|g| format!("{}: {}", g.cause.name(), g.reason))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("unexpected TypeScript call inventory: {problem}"));
        }
        let mut citations = Citations {
            sources,
            rows: HashMap::new(),
        };
        let facts = reply.collection_mut();
        let definitions = definitions(facts, document, index)?;
        let mut symbols = Vec::new();
        for row in &definitions.rows {
            let declaration = row.declaration;
            let evidence = citations.cite(declaration.stated())?;
            let data = fact(
                declaration,
                definitions.header(row),
                &evidence,
                &row.methods,
                &definitions.shapes,
            );
            for field in declaration.local_fields() {
                symbols.push(field_record(
                    (row.file, &row.qualified, &row.id),
                    field,
                    citations.cite(&field.declaration)?,
                    &definitions.shapes,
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
        symbols.sort_by(|a, b| a.fact_id().cmp(b.fact_id()));
        if let Some(calls) = &document.calls {
            let mut rows = calls
                .iter()
                .map(|call| definitions.call(call, &mut citations))
                .collect::<Result<Vec<_>, _>>()?;
            rows.sort_by(|a, b| a.fact_id().cmp(b.fact_id()));
            facts.sections.push(Section::Calls(rows));
            facts.capabilities.sections.push(SectionName::Calls);
        }
        facts.sections.push(Section::Symbols(symbols));
        facts.capabilities.sections.push(SectionName::Symbols);
        let known: HashSet<_> = facts.evidence.iter().map(|row| row.id.clone()).collect();
        let mut evidence: Vec<_> = citations
            .rows
            .into_values()
            .filter(|row| !known.contains(&row.id))
            .collect();
        evidence.sort_by(|a, b| a.id.cmp(&b.id));
        facts.evidence.extend(evidence);
        facts.limitations = Some(limitations(document, &self.provider));
        state_premise(facts, &self.provider);
        Ok(())
    }
}

/// State what the provider could not give, as part of the premise of the scan. A coverage gap is a
/// window and would change import verdicts that do not read declarations (AD-3420). The `unknowns`
/// reply of the Shared Query carries the premise.
fn note(facts: &mut Facts, text: &str) {
    let premise = facts.scope_premise.take().unwrap_or_default();
    facts.scope_premise = Some(if premise.is_empty() {
        text.to_owned()
    } else {
        format!("{premise}; {text}")
    });
}

/// Retain what the run could not state, each with its cause and its place (AD-4421).
fn limitations(document: &Declarations, provider: &Provider) -> Vec<Limitation> {
    let version = provider.typescript;
    // One compiler message is one limitation. A tolerated option error reaches us as an input error
    // of the project, as a configuration diagnostic and as a program diagnostic: keep the coded one.
    let mut seen = std::collections::HashSet::new();
    let coded: Vec<Limitation> = provider
        .configuration
        .iter()
        .map(|found| (TypescriptCause::CompilerInput, found))
        .chain(
            provider
                .diagnostics
                .iter()
                .map(|found| (TypescriptCause::Diagnostic, found)),
        )
        .filter(|(_, found)| {
            // The place is part of the identity: one message can stand at two places.
            let place = found.at.as_ref().map(|at| (&at.file, at.line, at.column));
            seen.insert((found.message.as_str(), place))
        })
        .map(|(cause, found)| Limitation {
            producer_version: version.to_owned(),
            cause: Cause::Typescript(cause),
            reason: found.message.clone(),
            code: Some(found.code.clone()),
            file: found.at.as_ref().map(|at| at.file.clone()),
            line: found.at.as_ref().map(|at| at.line),
            column: found.at.as_ref().map(|at| at.column),
            evidence_ids: Vec::new(),
        })
        .collect();
    let gaps = document
        .gaps
        .iter()
        .filter(|gap| {
            !(gap.cause == TypescriptCause::CompilerInput
                && coded.iter().any(|kept| kept.reason == gap.reason))
        })
        .map(|gap| Limitation {
            producer_version: version.to_owned(),
            cause: Cause::Typescript(gap.cause),
            reason: gap.reason.clone(),
            code: None,
            file: gap.at.as_ref().map(|at| at.file().to_owned()),
            line: gap.at.as_ref().map(Citation::line),
            column: gap.at.as_ref().and_then(Citation::span).map(|at| at.column),
            evidence_ids: Vec::new(),
        });
    let mut all: Vec<Limitation> = gaps.collect();
    all.extend(coded);
    all
}

/// State what the run measured and what it could not state, in the premise of the scan. The text
/// derives from the retained limitations and replaces none of them.
fn state_premise(facts: &mut Facts, provider: &Provider) {
    let mut codes: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    let mut causes: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for found in facts.limitations.iter().flatten() {
        match &found.code {
            Some(code) => *codes.entry(code).or_default() += 1,
            None => *causes.entry(found.cause.name()).or_default() += 1,
        }
    }
    if !codes.is_empty() {
        let mut ranked: Vec<_> = codes.iter().collect();
        ranked.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
        let listed: Vec<String> = ranked
            .iter()
            .map(|(code, n)| format!("{code} x{n}"))
            .collect();
        let reason = format!(
            "typescript_diagnostics: the project does not type-check: {} diagnostics ({})",
            codes.values().sum::<usize>(),
            listed.join(", ")
        );
        note(facts, &reason);
    }
    let gaps: Vec<String> = causes
        .iter()
        .map(|(cause, n)| format!("{n} {cause}"))
        .collect();
    note(
        facts,
        &format!(
            "the TypeScript declarations are those of TypeScript {} (native tsrs, tsconfig {}){}",
            provider.typescript,
            provider
                .tsconfig_sha256
                .get(..12)
                .unwrap_or(&provider.tsconfig_sha256),
            if gaps.is_empty() {
                String::new()
            } else {
                format!("; not stated: {}", gaps.join(", "))
            }
        ),
    );
}
