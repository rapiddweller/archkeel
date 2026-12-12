// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The state that the collection fills: gaps, evidence, file facts and the edges. Each part of the
//! collector (`edges`, `declared`, `module_edges`) adds to it; this module imports none of them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use archkeel_facts::data::{GapData, GapEffect};
use archkeel_facts::envelope::Target;
use archkeel_facts::envelope::{Evidence, FileFact};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::CallOperation;
use archkeel_facts::vocab::{Area, EvidenceClass, ResolutionDimension};
use archkeel_facts::{GapFact, ImportFact, Record, SymbolFact};

use crate::crates::Problem;
use crate::modules::Edge;
use crate::scan::{Reference, Site};
use crate::tree::Module;

#[path = "builder_gap_record.rs"]
mod gap_record;
mod written;

use gap_record::{pool_str, unknown_id_key, CompactNamedSite, CompactPairGap};

#[derive(Default)]
pub(crate) struct PlatformSites {
    pub(crate) excluded: BTreeSet<(String, i64, i64)>,
    pub(crate) built: BTreeSet<(String, i64, i64)>,
}

impl PlatformSites {
    pub(crate) fn decides(&self, file: &str, site: &Site) -> bool {
        let at = (file.to_owned(), site.line, site.column);
        self.excluded.contains(&at) || self.built.contains(&at)
    }
}

/// Interned strings shared across pair gaps and named sites (#1942).
#[derive(Default)]
struct StringPool {
    values: Vec<String>,
    index: HashMap<String, u32>,
    overflowed: bool,
}

impl StringPool {
    fn intern(&mut self, value: &str) -> u32 {
        if let Some(&id) = self.index.get(value) {
            return id;
        }
        let Ok(id) = u32::try_from(Vec::len(&self.values)) else {
            self.overflowed = true;
            return u32::MAX;
        };
        self.values.push(value.to_owned());
        self.index.insert(value.to_owned(), id);
        id
    }
}

/// How an edge is written: a path in source, or a dependency that a manifest declares. The form
/// is part of the identity of the import record.
#[derive(Clone, Copy)]
pub(crate) enum Form {
    Import,
    Declared,
}

impl Form {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Declared => "declared",
        }
    }
}

/// Where an edge starts: the module, the file that cites it and the kind of the evidence. A
/// declared dependency starts in the main module of its crate and cites its manifest.
#[derive(Clone, Copy)]
pub(crate) struct Origin<'a> {
    pub(crate) module: &'a str,
    pub(crate) rel: &'a str,
    pub(crate) form: Form,
}

impl<'a> Origin<'a> {
    pub(crate) fn of(module: &'a Module) -> Self {
        Self {
            module: &module.module,
            rel: &module.rel,
            form: Form::Import,
        }
    }
}

type ImportKey = (String, String, String);

#[derive(Default)]
pub(crate) struct Builder {
    pub(crate) gaps: BTreeMap<String, Record<GapFact>>,
    strings: StringPool,
    pair_gaps: Vec<CompactPairGap>,
    pair_gap_index: HashMap<(u32, u32, u32), u32>,
    named_sites: Vec<CompactNamedSite>,
    named_site_index: HashMap<(u32, u32, u32), u32>,
    pub(crate) evidence: BTreeMap<String, Evidence>,
    pub(crate) files: Vec<FileFact>,
    pub(crate) calls: Vec<Record<archkeel_facts::CallFact>>,
    pub(crate) imports: Vec<Record<ImportFact>>,
    pub(crate) symbols: Vec<Record<SymbolFact>>,
    pub(crate) targets: Vec<Target>,
    pub(crate) seen: BTreeSet<ImportKey>,
    /// The manifests of the crates: each is a module that holds the declared dependencies.
    pub(crate) manifests: Vec<String>,
    /// A proof of the scan rests on a registry identity that `Cargo.lock` records (AD-774).
    pub(crate) lock_premise: bool,
    /// The request leaves test scope out: a dev-dependency is then no edge.
    pub(crate) exclude_tests: bool,
    /// The modules that the body of each `macro_rules!` names from the crate root, by the module
    /// of the file and the id of the definition in it.
    pub(crate) macro_uses: BTreeMap<(String, usize), Vec<(Edge, Reference)>>,
    /// The reasons why the scan cannot read the body of each `macro_rules!`, by the same key.
    pub(crate) macro_unknowns: BTreeMap<(String, usize), Vec<String>>,
    /// The modules where a macro call may write an impl that is not anchored there, with the file
    /// and the site of the first such call: each module that may reach one gets a pair gap
    /// (#1371, AD-516).
    /// The pairs that have a pair gap: one gap is enough for each pair.
    pub(crate) gapped: HashMap<(u32, u32), u32>,
    /// The outcomes that the edges ended, for the invariant of the extraction
    /// (`edges_extracted.rs`): a running total, and the references and macro calls by file.
    pub(crate) ended: usize,
    pub(crate) ended_references: BTreeMap<String, usize>,
    pub(crate) ended_calls: BTreeMap<String, usize>,
    /// Modules with a path to code whose value transfers the scan does not read.
    /// The compiler's written records for each configuration.
    pub(crate) type_reach: Vec<crate::type_reach_facts::Facts>,
    /// Why the scan has no compiler facts, when it has none (AD-2260 rule 14).
    pub(crate) facts_missing: Option<archkeel_facts::door::Unavailability>,
}

impl Builder {
    pub(crate) fn with_exclude_tests(exclude_tests: bool) -> Self {
        Self {
            exclude_tests,
            ..Self::default()
        }
    }

    /// Take materialized gaps and return a lightweight `Builder` holding only compact named sites.
    pub(crate) fn take_gaps_and_named_sites(&mut self) -> (Vec<Record<GapFact>>, Self) {
        self.pair_gap_index = HashMap::new();
        self.named_site_index = HashMap::new();
        self.gapped = HashMap::new();
        let gaps = std::mem::take(&mut self.gaps);
        let pair_gaps = std::mem::take(&mut self.pair_gaps);
        let named_sites = std::mem::take(&mut self.named_sites);
        let mut strings = std::mem::take(&mut self.strings);
        strings.index = HashMap::new();
        let mut all = Vec::with_capacity(BTreeMap::len(&gaps) + Vec::len(&pair_gaps));
        all.extend(gaps.into_values());
        all.extend(
            pair_gaps
                .into_iter()
                .map(|entry| entry.to_record(&strings.values)),
        );
        if strings.overflowed {
            let msg = "Internal collector string-pool index limit exceeded";
            all.push(Record::unknown_gap(msg, None, "", GapFact::collection(msg, "")).1);
        }
        all.sort_by(|left, right| left.id.cmp(&right.id));
        all.dedup_by(|later, earlier| later.id == earlier.id);
        (
            all,
            Self {
                strings,
                named_sites,
                ..Self::default()
            },
        )
    }

    /// Stream compact named sites in exact `UNKNOWN-*` id order without bulk `Record` allocation.
    pub(crate) fn stream_named_sites(&self, emit: &mut impl FnMut(&Record<GapFact>)) {
        let strings = &self.strings.values;
        let mut order: Vec<(u64, usize)> = self
            .named_sites
            .iter()
            .enumerate()
            .map(|(slot, entry)| {
                let key = unknown_id_key(
                    pool_str(strings, entry.reason),
                    pool_str(strings, entry.evidence),
                    pool_str(strings, entry.source),
                );
                (key, slot)
            })
            .collect();
        order.sort_unstable_by_key(|&(key, _)| key);
        for (_, slot) in order {
            if let Some(entry) = self.named_sites.get(slot) {
                emit(&entry.to_record(strings));
            }
        }
    }

    pub(crate) fn gap(&mut self, reason: &str, evidence: Option<&str>, module: &str) {
        let fact = GapFact::collection(reason, module);
        let (id, record) = Record::unknown_gap(reason, evidence, module, fact);
        self.gaps.entry(id).or_insert(record);
    }

    pub(crate) fn edges_gap(&mut self, at: (&str, &str), sources: &[&str], note: Option<&str>) {
        let (reason, module) = at;
        let mut data = GapData::at(reason, module);
        let sources = sources.iter().copied().map(ModuleName::new).collect();
        data.effect = Some(GapEffect::Edges { sources });
        let fact = GapFact::CollectionGap(data);
        let (id, record) = Record::unknown_gap(reason, note, module, fact);
        self.gaps.entry(id).or_insert(record);
    }

    pub(crate) fn external_origin(&mut self, module: &str, evidence: &str, package: &str) {
        let reason = format!("A re-export reaches unread package {package}: its origin is unknown");
        self.edges_gap((&reason, module), &[module], Some(evidence));
    }

    /// The gap of one pair: the scan cannot tell whether `source` uses `target` (#953). The host
    /// drops it when the contract lets the component of `source` use the component of `target`.
    pub(crate) fn pair_gap(
        &mut self,
        reason: &str,
        evidence: &str,
        pair: (&str, &str),
        dispatch: Option<ResolutionDimension>,
        no_name_route: bool,
    ) -> u32 {
        let (source, target) = pair;
        let reason_id = self.strings.intern(reason);
        let evidence_id = self.strings.intern(evidence);
        let source_id = self.strings.intern(source);
        if let Some(&slot) = self
            .pair_gap_index
            .get(&(reason_id, evidence_id, source_id))
        {
            return slot;
        }
        let target_id = self.strings.intern(target);
        let slot = u32::try_from(Vec::len(&self.pair_gaps)).unwrap_or(u32::MAX);
        self.pair_gaps.push(CompactPairGap {
            source: source_id,
            target: target_id,
            reason: reason_id,
            evidence: evidence_id,
            other_calls: BTreeSet::new(),
            dispatch: dispatch.is_some(),
            runtime_effects: dispatch == Some(ResolutionDimension::RuntimeEffects),
            no_name_route,
        });
        self.pair_gap_index
            .insert((reason_id, evidence_id, source_id), slot);
        slot
    }

    pub(crate) fn cite(&mut self, rel: &str, site: &Site) -> String {
        let evidence = Evidence::at(rel, site.line, site.end_line, site.column, &site.excerpt);
        let id = evidence.id.as_str().to_owned();
        self.evidence.insert(id.clone(), evidence);
        id
    }

    pub(crate) fn cite_span(&mut self, rel: &str, site: &Site) -> EvidenceId {
        let mut evidence = Evidence::at(rel, site.line, site.end_line, site.column, &site.excerpt);
        let id = span_id(&evidence);
        evidence.id = EvidenceId::new(&id);
        let evidence_id = evidence.id.clone();
        self.evidence.insert(id, evidence);
        evidence_id
    }

    pub(crate) fn cite_call_span(
        &mut self,
        rel: &str,
        site: &Site,
        call: &FactId,
        target: (&FactId, &ModuleName, CallOperation),
    ) -> EvidenceId {
        let mut evidence = Evidence::at(rel, site.line, site.end_line, site.column, &site.excerpt);
        let id = call_span_id(&evidence, call, target);
        evidence.id = EvidenceId::new(&id);
        let evidence_id = evidence.id.clone();
        self.evidence.insert(id, evidence);
        evidence_id
    }

    pub(crate) fn problem(&mut self, problem: &Problem, modules: &BTreeMap<&str, &str>) {
        let module = modules.get(problem.file.as_str()).copied().unwrap_or("");
        self.gap(&problem.reason, None, module);
    }

    /// The file fact of a module, with the evidence of its first line.
    pub(crate) fn file(
        &mut self,
        (rel, module, package): (&str, &str, &str),
        blank: bool,
        cited: Evidence,
    ) {
        let evidence_id = cited.id.as_str().to_owned();
        self.evidence.insert(evidence_id.clone(), cited);
        let mut file = FileFact::of((rel, module), blank, evidence_id);
        file.package = PackageName::new(package);
        self.files.push(file);
    }
}

/// Identify an exact span by its location and text, apart from a display excerpt.
fn span_id(evidence: &Evidence) -> String {
    stable_id(
        "RSSPAN",
        &[
            Part::Text(&evidence.file),
            Part::Number(evidence.line),
            Part::Number(evidence.end_line),
            Part::Number(evidence.column),
            Part::Text(&evidence.excerpt),
        ],
    )
}

/// Bind the exact operation citation to the call and the producer's selected declaration.
pub(crate) fn call_span_id(
    evidence: &Evidence,
    call: &FactId,
    (definition, root, operation): (&FactId, &ModuleName, CallOperation),
) -> String {
    stable_id(
        "RSCALLPROOF",
        &[
            Part::Text(&span_id(evidence)),
            Part::Text(call.as_str()),
            Part::Text(definition.as_str()),
            Part::Text(root.as_str()),
            Part::Text(operation.as_str()),
        ],
    )
}

/// The record of one import: the edge from `module` along the path `specifier`, between `subjects`.
pub(crate) fn import_record(
    (identity, evidence): (&str, String),
    (module, specifier): (&str, &str),
    mut subjects: Vec<String>,
    data: ImportFact,
) -> Record<ImportFact> {
    subjects.sort();
    subjects.dedup();
    Record {
        id: FactId::new(identity),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: format!("{module} imports {specifier}"),
        subjects,
        evidence_ids: vec![EvidenceId::new(evidence)],
        fact_ids: Vec::new(),
        data,
    }
}
