// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The generic validation of a reply: the language-neutral checks of
//! `ir/facts_validation.py:validate_source_facts` (lines 5716-6204), run once (AD-346).
//!
//! The messages are the messages of the Python checks, so a diagnostic does not change. This file
//! checks the envelope: coverage counts, unique ids, inputs, evidence paths and ranges, file
//! evidence and sections against capabilities. The validation block of the reply states the
//! registered sets and the features that Admission checks (`validation.rs`, AD-688).
//! `validate_records` checks the records and `bindings` binds each record to its module.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::{
    Coverage, Evidence, EvidenceFacts, Facts, FileFact, Input, OwnedFile, Role,
};
use archkeel_facts::identity::inside;
use archkeel_facts::{CallFact, FactData, GapFact, Section, SymbolFact};

/// `_unique` of the Python checks: no duplicate and no empty value.
pub(crate) fn unique<'a, I: IntoIterator<Item = &'a str>>(
    values: I,
    label: &str,
) -> Result<HashSet<&'a str>, String> {
    let mut seen = HashSet::new();
    let mut count = 0usize;
    for value in values {
        count += 1;
        seen.insert(value);
    }
    check_keys(label, seen.len() != count, seen.contains(""))?;
    Ok(seen)
}

fn check_keys(label: &str, duplicate: bool, empty: bool) -> Result<(), String> {
    if duplicate {
        return Err(format!("duplicate {label}"));
    }
    if empty {
        return Err(format!("empty {label}"));
    }
    Ok(())
}

fn relative(path: &str, label: &str) -> Result<(), String> {
    if inside(path) {
        Ok(())
    } else {
        Err(format!("{label} must stay inside the snapshot"))
    }
}

fn digest(text: &str, label: &str) -> Result<(), String> {
    let hex = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if text.len() == 64 && hex {
        Ok(())
    } else {
        Err(format!("{label} must be a SHA-256 digest"))
    }
}

/// The checks of the Python decoder that serde does not make: relative paths and digests.
fn decoder_checks(facts: &Facts) -> Result<(), String> {
    digest(&facts.adapter.code_digest, "adapter.code_digest")?;
    digest(&facts.source.source_digest, "source.source_digest")?;
    for input in &facts.inputs {
        relative(&input.path, "input.path")?;
        digest(&input.digest, "input.digest")?;
    }
    for file in &facts.files {
        relative(&file.rel_path, "file.rel_path")?;
    }
    for path in &facts.coverage.selected_files {
        relative(path, "coverage.selected_files")?;
    }
    for target in &facts.imports {
        if let archkeel_facts::envelope::Target::Local {
            file,
            runtime_file,
            declaration_file,
            ..
        } = target
        {
            relative(file, "target.file")?;
            for path in [runtime_file, declaration_file].into_iter().flatten() {
                relative(path, "target.runtime_file")?;
            }
        }
    }
    Ok(())
}

/// The value invariants of each record (`Record::invariants`): the gaps of the coverage and the
/// records of each section. They were checks of the decode; here both doors run them (AD-406).
pub(crate) fn invariants(facts: &Facts) -> Result<(), String> {
    facts
        .coverage
        .gaps
        .iter()
        .try_for_each(|record| record.invariants())
        .and_then(|()| {
            facts
                .sections
                .iter()
                .try_for_each(|section: &Section| section.invariants())
        })
        .map_err(str::to_owned)
}

fn coverage_checks(coverage: &Coverage) -> Result<HashSet<&str>, String> {
    let selected = unique(
        coverage.selected_files.iter().map(String::as_str),
        "selected file",
    )?;
    let count = selected.len() as u64;
    if !(coverage.files_parsed <= coverage.files_read && coverage.files_read <= count) {
        return Err("impossible collection coverage counts".to_owned());
    }
    let gaps = !coverage.gaps.is_empty();
    if coverage.files_parsed < count && !gaps {
        return Err("unobserved selected files require coverage gaps".to_owned());
    }
    if !coverage.full_scope && !gaps {
        return Err("partial collection requires coverage gaps".to_owned());
    }
    // A gap that withholds symbols only (AD-564) leaves the import scope complete (AD-3420).
    let imports_open = coverage.gaps.iter().any(|gap| {
        !matches!(gap.payload(), GapFact::CollectionGap(data)
            if matches!(data.effect, Some(GapEffect::Symbols { .. })))
    });
    if coverage.full_scope && (imports_open || coverage.files_parsed != count) {
        return Err("complete collection contradicts coverage gaps or counts".to_owned());
    }
    Ok(selected)
}

/// The checked indexes for one reply. Only selected non-module files can have an owner.
pub(crate) struct Envelope<'a> {
    pub(crate) files: HashMap<&'a str, &'a FileFact>,
    pub(crate) by_path: HashMap<&'a str, &'a str>,
    pub(crate) owned: HashMap<&'a str, &'a str>,
    pub(crate) inputs: HashSet<&'a str>,
    pub(crate) file_ids: HashSet<&'a str>,
    pub(crate) evidence: HashMap<&'a str, &'a Evidence>,
}

fn evidence_index(sites: &[Evidence]) -> Result<HashMap<&str, &Evidence>, String> {
    let index: HashMap<_, _> = sites.iter().map(|site| (site.id.as_str(), site)).collect();
    check_keys(
        "evidence id",
        index.len() != sites.len(),
        index.contains_key(""),
    )?;
    Ok(index)
}

fn input_paths<'a>(
    entries: &'a [Input],
    selected: &HashSet<&str>,
) -> Result<(HashSet<&'a str>, HashSet<&'a str>), String> {
    let inputs = unique(
        entries.iter().map(|item| item.path.as_str()),
        "resolution input",
    )?;
    let selected_inputs: HashSet<&str> = entries
        .iter()
        .filter(|item| item.role == Role::Selected)
        .map(|item| item.path.as_str())
        .collect();
    if !selected_inputs.is_subset(selected) {
        return Err("selected input is outside selected coverage".to_owned());
    }
    Ok((inputs, selected_inputs))
}

/// Keep the validated sets for reference checks on the same reply.
pub(crate) fn envelope(facts: &Facts) -> Result<Envelope<'_>, String> {
    decoder_checks(facts)?;
    let selected = coverage_checks(&facts.coverage)?;
    let (inputs, selected_inputs) = input_paths(&facts.inputs, &selected)?;
    let file_ids = unique(facts.files.iter().map(|item| item.id.as_str()), "file id")?;
    let mut modules = HashMap::with_capacity(facts.files.len());
    let mut by_path = HashMap::with_capacity(facts.files.len());
    for file in &facts.files {
        modules.insert(file.module.as_str(), file);
        by_path.insert(file.rel_path.as_str(), file.module.as_str());
    }
    check_keys(
        "module identity",
        modules.len() != facts.files.len(),
        modules.contains_key(""),
    )?;
    if !by_path.keys().all(|path| selected_inputs.contains(path)) {
        return Err("observed module needs a selected input".to_owned());
    }
    let files = facts.files.len() as u64;
    if files > facts.coverage.files_parsed {
        return Err("observed modules exceed parsed files".to_owned());
    }
    let owned = owned_files(&facts.owned_files, &modules, &by_path, &selected_inputs)?;
    // A parsed file that belongs to another module (a Dart part, AD-468) has no module of its own.
    if files.checked_add(owned.len() as u64) != Some(facts.coverage.files_parsed) {
        return Err("each parsed source file needs an observed module".to_owned());
    }
    if facts.coverage.full_scope && facts.coverage.files_parsed > 0 && files == 0 {
        return Err("complete parsed source needs an observed module".to_owned());
    }
    let evidence = evidence_index(&facts.evidence)?;
    evidence_checks(facts, &inputs, &evidence)?;
    navigation_checks(facts, &evidence, &modules)?;
    capability_checks(facts)?;
    check_keys(
        "module path",
        by_path.len() != facts.files.len(),
        by_path.contains_key(""),
    )?;
    Ok(Envelope {
        files: modules,
        by_path,
        owned,
        inputs,
        file_ids,
        evidence,
    })
}

/// Each owned file (a Dart part, AD-468) is a selected input that is no module file, has one owner
/// that is a module, and names a module that is no module. Admission relies on these files for the
/// evidence of a part and for the parsed count (AD-688), so the check is part of its minimum.
fn owned_files<'a>(
    parts: &'a [OwnedFile],
    modules: &HashMap<&str, &FileFact>,
    by_path: &HashMap<&str, &str>,
    selected_inputs: &HashSet<&str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    let mut owned = HashMap::with_capacity(parts.len());
    for file in parts {
        let path = file.rel_path.as_str();
        let owner = file.owner.as_str();
        if by_path.contains_key(path)
            || !modules.contains_key(owner)
            || modules.contains_key(file.module.as_str())
            || owned.insert(path, owner).is_some()
        {
            return Err(format!(
                "the owned file {} has no unique owner",
                file.rel_path
            ));
        }
        if !selected_inputs.contains(path) {
            return Err("an owned file needs a selected input".to_owned());
        }
    }
    Ok(owned)
}

fn evidence_checks(
    facts: &Facts,
    inputs: &HashSet<&str>,
    by_id: &HashMap<&str, &Evidence>,
) -> Result<(), String> {
    for entry in &facts.evidence {
        if !inside(&entry.file) {
            return Err("evidence path escapes source snapshot".to_owned());
        }
        if !inputs.contains(entry.file.as_str()) {
            return Err("evidence needs a digested input".to_owned());
        }
        if entry.line < 0 || entry.end_line < entry.line || entry.column < 0 {
            return Err("invalid evidence range".to_owned());
        }
    }
    for file in &facts.files {
        match by_id.get(file.evidence_id.as_str()) {
            None => return Err("file has dangling evidence reference".to_owned()),
            Some(evidence) if evidence.file != file.rel_path => {
                return Err("module evidence disagrees with source file".to_owned())
            }
            Some(_) => {}
        }
    }
    signature_references(facts, by_id)
}

fn signature_references(facts: &Facts, by_id: &HashMap<&str, &Evidence>) -> Result<(), String> {
    for section in &facts.sections {
        let Section::Symbols(rows) = section else {
            continue;
        };
        for row in rows {
            let (SymbolFact::Function(call) | SymbolFact::Method(call)) = row.payload() else {
                continue;
            };
            let spans = [
                call.signature_evidence_id.as_ref(),
                call.parameter_list_evidence_id.as_ref(),
                call.returns_evidence_id.as_ref(),
            ]
            .into_iter()
            .chain(call.parameters.iter().flat_map(|parameter| {
                [
                    parameter.position_evidence_id.as_ref(),
                    parameter.annotation_evidence_id.as_ref(),
                ]
            }));
            for id in spans.flatten() {
                let site = by_id
                    .get(id.as_str())
                    .ok_or("dangling signature evidence reference")?;
                signature_range(site)?;
            }
        }
    }
    Ok(())
}

fn signature_range(site: &Evidence) -> Result<(), String> {
    let lines = i64::try_from(site.excerpt.bytes().filter(|byte| *byte == b'\n').count()).ok();
    (lines.and_then(|lines| site.line.checked_add(lines)) == Some(site.end_line))
        .then_some(())
        .ok_or_else(|| "invalid signature evidence range".to_owned())
}

fn navigation_checks(
    facts: &Facts,
    by_id: &HashMap<&str, &Evidence>,
    files: &HashMap<&str, &FileFact>,
) -> Result<(), String> {
    if facts.source_call_candidates.is_empty() {
        return Ok(());
    }
    let mut calls = HashMap::new();
    let mut symbols = HashMap::new();
    for section in &facts.sections {
        match section {
            Section::Calls(rows) => calls.extend(rows.iter().map(|row| (row.fact_id(), row))),
            Section::Symbols(rows) => symbols.extend(rows.iter().map(|row| (row.fact_id(), row))),
            _ => {}
        }
    }
    for candidate in &facts.source_call_candidates {
        let valid = (|| {
            let call = calls.get(&candidate.call_id)?;
            let CallFact::Calls(data) = call.payload() else {
                return None;
            };
            let symbol = symbols.get(&candidate.declaration_id)?;
            let declaration = symbol.payload().fields();
            let call_site = by_id.get(candidate.call_evidence.as_str())?;
            let declaration_site = by_id.get(candidate.declaration_evidence.as_str())?;
            let source_file = files.get(data.source_module.as_str())?;
            let target_module = declaration.module??;
            let target_file = files.get(target_module)?;
            let symbol_site = symbol
                .evidence_ids
                .first()
                .and_then(|id| by_id.get(id.as_str()))?;
            let record = matches!(
                symbol.payload(),
                SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
            ) && call.evidence_ids.contains(&candidate.call_evidence)
                && data.source_module.as_str() == candidate.source_module
                && data.expression == candidate.expression
                && declaration.qualified_name == Some(candidate.target.as_str())
                && target_module == candidate.target_module
                && call_site.file == source_file.rel_path
                && declaration_site.file == target_file.rel_path
                && symbol_site.file == declaration_site.file
                && symbol_site.line == declaration_site.line;
            record.then_some(())
        })()
        .is_some();
        if !valid {
            return Err("invalid source navigation evidence".to_owned());
        }
    }
    Ok(())
}

fn capability_checks(facts: &Facts) -> Result<(), String> {
    let names = unique(facts.sections.iter().map(Section::name), "section")?;
    let capabilities = &facts.capabilities;
    let declared = unique(
        capabilities.sections.iter().map(|name| name.as_str()),
        "capability section",
    )?;
    unique(
        capabilities.resolution_features.iter().map(String::as_str),
        "resolution feature",
    )?;
    unique(
        capabilities
            .constructs
            .iter()
            .map(|entry| entry.name.as_str()),
        "construct capability",
    )?;
    if names != declared {
        return Err("source sections disagree with declared capabilities".to_owned());
    }
    // The list serves only a language whose builtins have several written forms (#3085).
    if !facts.builtin_modules.is_empty() && !facts.analysis_capabilities().several_builtin_forms {
        return Err("builtin modules for a language with one written form of a builtin".to_owned());
    }
    Ok(())
}

/// Admit a non-language observation without inventing a module or language profile.
pub(crate) fn source(facts: &EvidenceFacts) -> Result<(), String> {
    digest(&facts.source.source_digest, "source.source_digest")?;
    for gap in &facts.coverage.gaps {
        gap.invariants().map_err(str::to_owned)?;
    }
    for input in &facts.inputs {
        digest(&input.digest, "input.digest")?;
    }
    let selected = coverage_checks(&facts.coverage)?;
    let (inputs, selected_inputs) = input_paths(&facts.inputs, &selected)?;
    let observed = unique(
        facts.sources.iter().map(|source| source.rel_path.as_str()),
        "source path",
    )?;
    unique(
        facts.sources.iter().map(|source| source.id.as_str()),
        "source id",
    )?;
    let by_id = evidence_index(&facts.evidence)?;
    unique(
        facts.entities.iter().map(|entity| entity.id.as_str()),
        "entity id",
    )?;
    if facts.coverage.files_parsed != facts.sources.len() as u64
        || facts.coverage.files_read < facts.coverage.files_parsed
        || facts.inputs.iter().any(|input| !inside(&input.path))
    {
        return Err("invalid source coverage".to_owned());
    }
    if observed.len() as u64 != facts.coverage.files_parsed || !observed.is_subset(&selected_inputs)
    {
        return Err("source paths disagree with selected coverage".to_owned());
    }
    let files: HashMap<_, _> = facts
        .sources
        .iter()
        .map(|source| (&source.id, source))
        .collect();
    for source in &facts.sources {
        if !selected.contains(source.rel_path.as_str())
            || !inputs.contains(source.rel_path.as_str())
            || !selected_inputs.contains(source.rel_path.as_str())
            || by_id
                .get(source.evidence_id.as_str())
                .is_none_or(|site| site.file != source.rel_path)
        {
            return Err("source needs a selected input and file evidence".to_owned());
        }
    }
    for site in &facts.evidence {
        if !inputs.contains(site.file.as_str())
            || site.line < 0
            || site.end_line < site.line
            || site.column < 0
        {
            return Err("invalid source evidence".to_owned());
        }
    }
    for entity in &facts.entities {
        let Some(file) = files.get(&entity.source_id) else {
            return Err("entity needs an observed source".to_owned());
        };
        if by_id
            .get(entity.evidence_id.as_str())
            .is_none_or(|site| site.file != file.rel_path)
        {
            return Err("entity evidence disagrees with its source".to_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/validate_tests.rs"]
pub(crate) mod tests;
