// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import survey of one package (AD-454): the selected sources with their digests, the file
//! fact of each library, the owner of each part, the import records with their targets and a
//! gap for each case that the survey does not prove.
//!
//! The survey publishes explicit class, enum, function and method symbols, imports, unknowns and
//! the written call sites without targets (AD-2883). References and dependency symbols remain
//! unsupported.

pub(crate) mod binding;
mod budget;
pub(crate) mod claims;
pub(crate) mod config;
mod edges;
pub(crate) mod index;
pub(crate) mod names;
mod package;
mod package_map;
mod parts;
mod pubspec_keys;
pub(crate) mod reply;
pub(crate) mod uri;
mod workspace;

use archkeel_facts::envelope::{Coverage, Evidence, FileFact, Input, Target};
#[cfg(test)]
use archkeel_facts::ids::FactId;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::request::DartRequest;
use archkeel_facts::{CallFact, GapFact, ImportFact, Record, SymbolFact};
use archkeel_source::{ReadScope, SourceTree};

use crate::discover::{discover, scan_roots, Discovery};
use crate::parse::DartParser;
use crate::records::{discovery_gaps, file_evidence, inputs, parse_gaps};
use crate::syntax::DirectiveKind;
use index::{Index, Kind};
#[cfg(test)]
use names::NamedGap;
use names::{GapName, Gaps, Place};

#[cfg(test)]
use budget::PARSE_BUDGET_BYTES;

/// The owner of one part file: the library whose module holds the edges of the part.
pub(crate) struct PartOwner {
    /// The path of the part file.
    pub part: String,
    /// The module that holds the edges of the part.
    pub module: ModuleName,
    /// The module that the path of the part would name if it were a library.
    pub part_module: ModuleName,
}

/// The typed result of the survey. `unknowns` and `coverage.gaps` hold the same records.
pub(crate) struct Survey {
    /// The selected test sources that the request leaves out.
    pub excluded: Vec<String>,
    /// Sorted by path: the selected sources and the `pubspec.yaml`.
    pub inputs: Vec<Input>,
    /// The glob of each scan root.
    pub scope: Vec<String>,
    /// One file fact for each library that the survey proves, sorted by path.
    pub files: Vec<FileFact>,
    /// Sorted by the path of the part.
    pub parts: Vec<PartOwner>,
    /// Sorted by id; `targets` holds one target for each record, in the same order.
    pub imports: Vec<Record<ImportFact>>,
    pub symbols: Vec<Record<SymbolFact>>,
    /// Sorted by id: one unresolved record for each written call (AD-2883).
    pub calls: Vec<Record<CallFact>>,
    /// The target of each import record, in the order of `imports`.
    pub targets: Vec<Target>,
    /// Sorted by id.
    pub unknowns: Vec<Record<GapFact>>,
    /// The survey gaps of `unknowns` with their names, sorted by id.
    #[cfg(test)]
    pub named: Vec<NamedGap>,
    /// The coverage of the survey, with its gaps.
    pub coverage: Coverage,
    /// Sorted by id.
    pub evidence: Vec<Evidence>,
}

/// The survey of `request`. An error is a refusal of the whole request, never a partial survey.
pub(crate) fn survey(
    request: &DartRequest,
    call_sites: bool,
    scope: ReadScope,
) -> Result<Survey, String> {
    let roots = scan_roots(&request.scope.roots);
    SourceTree::open_root(&request.source.root)?;
    let mut source_tree = SourceTree::scoped(&request.source.root, scope);
    let found = discover(
        &mut source_tree,
        &request.scope.namespace,
        &roots,
        request.excludes_test_sources(),
    )?;
    let mut gaps = Gaps::default();
    discovery_gaps(&found, &mut gaps.evidence, &mut gaps.records);
    let sources: &[crate::discover::Source] = &found.sources;
    let excluded: &[String] = &found.excluded;
    if sources.is_empty() && !excluded.is_empty() {
        gaps.plain(
            (".", 1),
            archkeel_facts::vocab::ExceptionName::SelectedRootError,
            "test exclusion leaves no selected Dart source",
            None,
        );
    }
    let root = &request.source.root;
    let own = (found.package_name.as_str(), found.package_dir.as_str());
    let config = config::config_gaps(&mut source_tree, root, own, &mut gaps);
    let mut index = parse_sources(&found, call_sites, &mut gaps)?;
    let (packages, map) =
        package::package_gaps(&mut source_tree, &found, &roots, &index, &mut gaps);
    index.packages = map;
    let owners = parts::owners(&mut source_tree, &index, &mut gaps);
    let built = edges::edges(&mut source_tree, &index, &owners, &mut gaps);
    parts::bind_runtime_owners(&mut gaps, &index, &owners);
    let mut files = file_facts(&index, &mut gaps);
    source_tree.measure_files(&mut files);
    let inputs = with_config(inputs(&found), config, packages);
    let parts: Vec<PartOwner> = owners
        .iter()
        .map(|(part, library)| PartOwner {
            part: found.sources[*part].rel_path.clone(),
            module: ModuleName::new(&found.sources[*library].module),
            part_module: ModuleName::new(&found.sources[*part].module),
        })
        .collect();
    let symbols = crate::symbols::records(&index, &owners, &mut gaps);
    let calls = if call_sites {
        crate::calls::records(&index, &owners, &symbols, &mut gaps)
    } else {
        Vec::new()
    };
    let unknowns: Vec<Record<GapFact>> = gaps.records.into_values().collect();
    #[cfg(test)]
    let named = gaps
        .named
        .into_iter()
        .map(|(id, name)| NamedGap {
            name,
            id: FactId::new(id),
        })
        .collect();
    let selected: Vec<String> = found.sources.iter().map(|s| s.rel_path.clone()).collect();
    // AD-468: the selected sources that the survey read; a part counts as a parsed file.
    let read = selected.len();
    Ok(Survey {
        excluded: found.excluded,
        inputs,
        // AD-468: the scope label of a root is `<root>/**`, as the model binds it to the roots.
        scope: roots.iter().map(|root| format!("{root}/**")).collect(),
        coverage: Coverage::of(
            (read, files.len() + parts.len()),
            selected,
            unknowns.clone(),
        ),
        files,
        parts,
        imports: built.imports,
        symbols,
        calls,
        targets: built.targets,
        unknowns,
        #[cfg(test)]
        named,
        evidence: gaps.evidence.into_values().collect(),
    })
}

/// The inputs with the package configuration, sorted by path.
fn with_config(mut inputs: Vec<Input>, config: Option<Input>, packages: Vec<Input>) -> Vec<Input> {
    inputs.extend(config);
    inputs.extend(packages);
    inputs.sort_by(|a, b| a.path.cmp(&b.path));
    inputs
}

/// Parse the directives of each source within the budget and give each source its kind. The
/// parse gaps are added to `gaps`; a concern of a URI that is not a plain string gets its name.
fn parse_sources<'a>(
    found: &'a Discovery,
    call_sites: bool,
    gaps: &mut Gaps,
) -> Result<Index<'a>, String> {
    let mut parser = DartParser::new()?;
    parser.call_sites = call_sites;
    let mut budget = budget::Budget::default();
    let collided: Vec<&str> = found
        .problems
        .iter()
        .filter(|problem| problem.kind == archkeel_facts::vocab::ExceptionName::DartModuleCollision)
        .map(|problem| problem.path.as_str())
        .collect();
    let mut syntax = Vec::with_capacity(found.sources.len());
    let mut declarations = Vec::with_capacity(found.sources.len());
    let mut calls = Vec::with_capacity(found.sources.len());
    let mut kinds = Vec::with_capacity(found.sources.len());
    for source in &found.sources {
        if let Err(reason) = budget.charge(&source.content) {
            let message = format!("{reason}; it is not parsed");
            gaps.named(
                GapName::ParseBudget,
                Place::File(&source.rel_path),
                &message,
            );
            syntax.push(None);
            declarations.push(Vec::new());
            calls.push(Vec::new());
            kinds.push(Kind::Unknown);
            continue;
        }
        let crate::parse::Parsed {
            syntax: parsed,
            loader,
            mirrors,
            declarations: found_declarations,
            calls: found_calls,
        } = parser.directives(&source.content);
        declarations.push(found_declarations);
        calls.push(found_calls);
        for operation in &loader {
            gaps.named(
                GapName::Isolate,
                Place::Operation(source, operation),
                "spawnUri can run another library",
            );
        }
        for operation in &mirrors {
            gaps.named(
                GapName::Mirrors,
                Place::Operation(source, operation),
                "mirror access can reach code without an import",
            );
        }
        for (span, kind, message) in parse_gaps(&parsed) {
            if kind == archkeel_facts::vocab::ExceptionName::DirectiveError {
                gaps.named(GapName::UriNotLiteral, Place::Span(source, span), message);
            } else {
                let cited = crate::records::cite(&mut gaps.evidence, source, span);
                gaps.plain((&source.rel_path, span.line), kind, message, Some(cited));
            }
        }
        let part = parsed
            .directives
            .iter()
            .any(|directive| directive.kind == DirectiveKind::PartOf);
        kinds.push(
            if parsed.first_error.is_some() || collided.contains(&source.rel_path.as_str()) {
                Kind::Unknown
            } else if part {
                Kind::Part
            } else {
                Kind::Library
            },
        );
        syntax.push(Some(parsed));
    }
    Ok(Index {
        package: &found.package_name,
        package_dir: &found.package_dir,
        modules: found
            .sources
            .iter()
            .map(|source| source.module.as_str())
            .collect(),
        sources: &found.sources,
        by_rel: found
            .sources
            .iter()
            .enumerate()
            .map(|(at, source)| (source.rel_path.as_str(), at))
            .collect(),
        syntax,
        declarations,
        calls,
        kinds,
        packages: package_map::PackageMap::default(),
    })
}

/// True when `raw` holds only Dart spec white space (` `, `\t`, `\n`, `\r`).
pub(crate) fn is_blank(raw: &[u8]) -> bool {
    raw.iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

/// The file fact of each library, sorted by path as the sources are.
fn file_facts(index: &Index<'_>, gaps: &mut Gaps) -> Vec<FileFact> {
    index
        .sources
        .iter()
        .zip(&index.kinds)
        .filter(|(_, kind)| **kind == Kind::Library)
        .map(|(source, _)| {
            let cited = file_evidence(&mut gaps.evidence, &source.rel_path, &source.content);
            let mut file = FileFact::of(
                (&source.rel_path, &source.module),
                is_blank(&source.content),
                cited,
                archkeel_facts::envelope::Publication::ImportsOnly,
            );
            file.is_test = Some(source.is_test);
            file
        })
        .collect()
}

/// Each edge as `<source module> import|export <target module>`, sorted.
#[cfg(test)]
pub(crate) fn edge_rows(found: &Survey) -> Vec<String> {
    let mut rows: Vec<String> = found
        .imports
        .iter()
        .map(|record| {
            let data = record.payload().data();
            let verb = if data.reexport { "export" } else { "import" };
            format!(
                "{} {verb} {}",
                data.source_module.as_str(),
                data.target_module.as_str()
            )
        })
        .collect();
    rows.sort();
    // AD-749: a `show` list gives one record for each name, and they share one edge.
    rows.dedup();
    rows
}

/// The count of the gaps by survey name, or by problem kind for a gap without a name.
#[cfg(test)]
pub(crate) fn gap_rows(found: &Survey) -> std::collections::BTreeMap<String, usize> {
    let mut rows = std::collections::BTreeMap::new();
    for record in &found.unknowns {
        let named = found.named.iter().find(|gap| &gap.id == record.fact_id());
        let key = match (named, record.payload()) {
            (Some(gap), _) => gap.name.as_str().to_owned(),
            (None, GapFact::ExceptionGap { exception, .. }) => exception.as_str().to_owned(),
            (None, _) => "other".to_owned(),
        };
        *rows.entry(key).or_insert(0) += 1;
    }
    rows
}

#[cfg(test)]
#[path = "../tests/unit/import_survey/survey_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "../tests/unit/import_survey/survey_package_tests.rs"]
mod package_tests;

#[cfg(test)]
#[path = "../tests/unit/import_survey/import_forms_tests.rs"]
mod import_forms_tests;

#[cfg(test)]
#[path = "../tests/unit/import_survey/plant_tests.rs"]
mod plant_tests;

#[cfg(test)]
#[path = "../tests/unit/import_survey/review_tests.rs"]
mod review_tests;
