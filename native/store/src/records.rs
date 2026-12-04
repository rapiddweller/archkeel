// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The record checks of `validate_source_facts` (AD-346): unique ids, dangling evidence and fact
//! references, the evidence class of each section, the construct capabilities, the member
//! inventories, the base declarations, the coverage gaps and the typed import targets.
//!
//! One pass reads each typed record through its `View` and keeps only small indexes. A field
//! that needs a Python source proof (`call_binding`, `numeric_operand`, ...) is refused: the store
//! does not check that proof, so it must not pass it on.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{ConstructSupport, DirectCall, Facts, Profile, Target};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    EvidenceClass, InventoryStatus, MemberKind, ResolutionDimension, Status,
};
use archkeel_facts::{
    CallFact, FactData, GapFact, ImportFact, IntoSection, Record, Section, SymbolFact,
};

use crate::bindings::Modules;
use crate::stored::{visit, Visitor};
use crate::validate::{unique, Envelope};
use crate::view::View;

/// The feature under which a reply states script effects and their gaps (AD-688: the feature,
/// which only a registered set can admit, is the condition; the profile adds nothing).
const SCRIPT_FEATURE: &str = "script-globals-v1";

type Index<'a, D> = HashMap<&'a FactId, &'a D>;

pub(crate) fn written_sites(facts: &Facts, envelope: &Envelope<'_>) -> Result<(), String> {
    let sites = facts
        .written_sites
        .iter()
        .flat_map(|written| &written.configurations)
        .flat_map(|configuration| &configuration.sites);
    for site in sites {
        if !envelope.evidence_ids.contains(site.evidence.as_str()) {
            return Err(format!(
                "dangling source evidence reference: {}",
                site.evidence
            ));
        }
    }
    Ok(())
}

pub(crate) fn direct_calls(facts: &Facts) -> Result<(), String> {
    let Some(witnesses) = &facts.direct_calls else {
        return Ok(());
    };
    if Vec::is_empty(witnesses) {
        return Ok(());
    }
    if facts.profile == Profile::Rust {
        return rust_direct_calls(facts, witnesses);
    }
    let (mut calls, mut functions, mut imports) = (HashMap::new(), HashMap::new(), HashMap::new());
    for section in &facts.sections {
        match section {
            Section::Calls(rows) => calls.extend(rows.iter().map(|row| (&row.id, &row.data))),
            Section::Symbols(rows) => functions.extend(rows.iter().map(|row| (&row.id, &row.data))),
            Section::Imports(rows) => imports.extend(rows.iter().map(|row| (&row.id, &row.data))),
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    let local: HashMap<_, _> = facts
        .imports
        .iter()
        .filter_map(|target| match target {
            Target::Local {
                import_id, module, ..
            } => Some((import_id, module)),
            _ => None,
        })
        .collect();
    if witnesses.iter().all(|link| {
        seen.insert(&link.0) && call_link(link, (&calls, &functions, &imports, &local)).is_some()
    }) {
        Ok(())
    } else {
        Err("invalid direct-call witness".to_owned())
    }
}

fn rust_direct_calls(facts: &Facts, witnesses: &[DirectCall]) -> Result<(), String> {
    let mut calls = HashMap::new();
    let mut symbols = HashMap::new();
    for section in &facts.sections {
        match section {
            Section::Calls(rows) => calls.extend(rows.iter().map(|row| (&row.id, row))),
            Section::Symbols(rows) => symbols.extend(rows.iter().map(|row| (&row.id, row))),
            _ => {}
        }
    }
    let evidence: HashMap<_, _> = facts.evidence.iter().map(|e| (&e.id, &e.file)).collect();
    let files: HashSet<_> = facts
        .files
        .iter()
        .map(|f| (&f.module, &f.rel_path))
        .collect();
    let mut seen = HashSet::new();
    let valid = witnesses.iter().all(|(site, target, binding)| {
        let Some(call) = calls.get(site) else {
            return false;
        };
        let Some(symbol) = symbols.get(target) else {
            return false;
        };
        let CallFact::Calls(data) = &call.data else {
            return false;
        };
        let (SymbolFact::Function(function) | SymbolFact::Method(function)) = &symbol.data else {
            return false;
        };
        let Nullable::Value(source_id) = &data.source_definition_id else {
            return false;
        };
        let Some(source) = symbols.get(source_id) else {
            return false;
        };
        let (SymbolFact::Function(source) | SymbolFact::Method(source)) = &source.data else {
            return false;
        };
        let method_matches = match &symbol.data {
            SymbolFact::Method(_) => {
                source.lexical_parent_id.is_some()
                    && source.lexical_parent_id == function.lexical_parent_id
                    && data.expression == function.name
            }
            _ => true,
        };
        seen.insert(site)
            && method_matches
            && binding.is_none()
            && source.module == data.source_module
            && source.qualified_name == data.source_scope
            && function.source_binding_unique == Some(true)
            && data.status == Status::Resolved
            && !data.candidates_truncated
            && data.targets.as_slice() == [function.qualified_name.as_str()]
            && data.target_evidence_ids.as_ref() == Some(&symbol.evidence_ids)
            && symbol.evidence_ids.iter().all(|id| {
                evidence
                    .get(id)
                    .is_some_and(|path| files.contains(&(&function.module, *path)))
            })
            && !symbol.evidence_ids.is_empty()
    });
    valid
        .then_some(())
        .ok_or_else(|| "invalid direct-call witness".to_owned())
}

fn call_link(
    (site, function, import): &DirectCall,
    (calls, symbols, imports, local): (
        &Index<CallFact>,
        &Index<SymbolFact>,
        &Index<ImportFact>,
        &Index<ModuleName>,
    ),
) -> Option<()> {
    let CallFact::Calls(call) = calls.get(site)? else {
        return None;
    };
    let SymbolFact::Function(target) = symbols.get(function)? else {
        return None;
    };
    let Nullable::Value(caller) = &call.source_definition_id else {
        return None;
    };
    let (SymbolFact::Function(source) | SymbolFact::Method(source)) = symbols.get(caller)? else {
        return None;
    };
    let valid = source.module == call.source_module
        && source.qualified_name == call.source_scope
        && target.source_binding_unique == Some(true)
        && Vec::is_empty(&target.decorators)
        && target.lexical_parent_id.is_none()
        && target.qualified_name == format!("{}.{}", target.module.as_str(), target.name)
        && call.status == Status::Resolved
        && !call.candidates_truncated
        && Vec::as_slice(&call.targets) == [target.qualified_name.as_str()];
    if !valid {
        return None;
    }
    let exact = match import {
        None => target.module == source.module && target.name == call.expression,
        Some(id) => {
            let ImportFact::Import(origin) = imports.get(id)? else {
                return None;
            };
            origin.source_module == source.module
                && origin.target_module == target.module
                && local.get(id) == Some(&&target.module)
                && origin.symbol.as_deref() == Some(target.name.as_str())
                && origin.binding.as_deref() == Some(call.expression.as_str())
                && origin.module_level_import
                && !origin.under_type_checking
                && origin.symbols_known
                && origin.source_binding_unique == Some(true)
        }
    };
    exact.then_some(())
}

/// Kinds whose proof is a Python check that the store does not port yet.
const UNCHECKED_KINDS: [&str; 5] = [
    "numeric_operand",
    "construct_selector",
    "source_role",
    "value_reference",
    "attribute_reference",
];

/// One member inventory receipt: its class, its kind, its ids and the attribute ids of the class.
struct Inventory {
    owner: String,
    kind: MemberKind,
    declared: HashSet<String>,
    attributes: Option<Vec<String>>,
}

/// The small indexes that the checks across records need.
struct Pass<'a> {
    facts: &'a Facts,
    envelope: &'a Envelope<'a>,
    modules: Modules<'a>,
    section: usize,
    position: usize,
    places: HashMap<String, (usize, usize)>,
    fact_refs: Vec<String>,
    methods: HashMap<String, HashSet<String>>,
    inventories: Vec<Inventory>,
    imports: HashMap<String, (Option<String>, Option<String>)>,
    effects: bool,
}

fn envelope_class(section: &Section, class: EvidenceClass) -> Result<(), String> {
    let unknowns = matches!(section, Section::Unknowns(_));
    match (unknowns, class) {
        (true, EvidenceClass::Unknown) | (false, EvidenceClass::Fact) => Ok(()),
        (true, _) => Err("source unknowns must be UNKNOWN".to_owned()),
        (false, _) => Err("measured source sections must contain FACT records".to_owned()),
    }
}

fn base_declarations(view: &View<'_>, section: &Section) -> Result<(), String> {
    let Some(bases) = view.data.base_declarations else {
        return Ok(());
    };
    if !matches!(section, Section::Symbols(_)) || view.kind != "class" {
        return Err("base declarations need a class symbol and typed base records".to_owned());
    }
    for base in bases {
        let count = base.candidate_count;
        let length = i64::try_from(base.targets.len()).unwrap_or(i64::MAX);
        let truncated = base.candidates_truncated.unwrap_or(false);
        let invalid = base.id.as_str().is_empty()
            || base.expression.is_empty()
            || base.targets.iter().any(String::is_empty)
            || count < length
            || (base.status == Status::Resolved && base.targets.len() != 1)
            || (base.status == Status::Unresolved && !base.targets.is_empty())
            || base.status == Status::Decided
            || (truncated && (base.status != Status::PartiallyResolved || count <= length))
            || base.evidence_ids.iter().any(|id| id.as_str().is_empty());
        if invalid {
            return Err("invalid typed base declaration".to_owned());
        }
    }
    Ok(())
}

impl Pass<'_> {
    fn construct(&self, view: &View<'_>) -> Result<(), String> {
        let Some(name) = view.data.construct else {
            return Ok(());
        };
        let declared = self
            .facts
            .capabilities
            .constructs
            .iter()
            .any(|entry| entry.name == name && entry.status != ConstructSupport::Unsupported);
        if declared {
            Ok(())
        } else {
            Err("source construct disagrees with declared capabilities".to_owned())
        }
    }

    fn index(&mut self, view: &View<'_>, section: &Section) -> Result<(), String> {
        let place = (self.section, self.position);
        if let Some(first) = self.places.insert(view.id.to_owned(), place) {
            return Err(self.duplicate(view, first));
        }
        if view.id.is_empty() {
            return Err("empty source record id".to_owned());
        }
        if self.envelope.file_ids.contains(view.id) {
            return Err("file and record ids collide".to_owned());
        }
        self.fact_refs
            .extend(view.fact_ids.iter().map(|id| id.as_str().to_owned()));
        self.effects |= view.kind == "script_namespace_effect";
        if view.kind == "method" {
            if let Some(parent) = view.data.lexical_parent_id {
                let methods = self.methods.entry(parent.to_owned()).or_default();
                methods.insert(view.id.to_owned());
            }
        }
        if let Some(inventories) = view.data.member_inventories {
            if !matches!(section, Section::Symbols(_)) || view.kind != "class" {
                return Err("member inventory needs its class owner".to_owned());
            }
            let attributes = view.data.attribute_declarations.map(|items| {
                items
                    .iter()
                    .map(|item| item.definition_id.as_str().to_owned())
                    .collect()
            });
            if inventories
                .iter()
                .any(|item| item.schema_version != "1.0.0")
            {
                return Err("unsupported member inventory version".to_owned());
            }
            for inventory in inventories {
                let ids = inventory
                    .definition_ids
                    .iter()
                    .map(|id| id.as_str().to_owned());
                self.inventories.push(Inventory {
                    owner: view.id.to_owned(),
                    kind: inventory.kind,
                    declared: ids.collect(),
                    attributes: attributes.clone(),
                });
            }
            let kinds: HashSet<MemberKind> = inventories.iter().map(|item| item.kind).collect();
            let statuses = inventories.iter().all(|item| {
                matches!(
                    item.status,
                    InventoryStatus::Complete | InventoryStatus::Partial
                )
            });
            if inventories.len() != 2 || kinds.len() != 2 || !statuses {
                return Err("member inventory needs one receipt per member kind".to_owned());
            }
        }
        if matches!(section, Section::Imports(_)) {
            let fields = (
                view.data.target_module.map(str::to_owned),
                view.data.target_package.map(str::to_owned),
            );
            self.imports.insert(view.id.to_owned(), fields);
        }
        Ok(())
    }
}

impl Pass<'_> {
    /// The refusal of a record id that two records use: the id, the kind and the place of each
    /// record (`file:line` of its first evidence), so the user can find both.
    fn duplicate(&self, view: &View<'_>, (section, position): (usize, usize)) -> String {
        let place = |ids: &[EvidenceId]| {
            let found = ids.first().and_then(|id| {
                let rows = self.facts.evidence.iter();
                rows.into_iter().find(|row| row.id == *id)
            });
            found.map_or_else(
                || "an unknown place".to_owned(),
                |row| format!("{}:{}", row.file, row.line),
            )
        };
        let mut earlier = Vec::new();
        if let Some(section) = self.facts.sections.get(section) {
            let mut seen = Evidence(&mut earlier);
            let _ = visit(section, position, position + 1, &mut seen);
        }
        format!(
            "duplicate source record id {} ({}) at {} and {}",
            view.id,
            view.kind,
            place(&earlier),
            place(view.evidence_ids)
        )
    }
}

/// The evidence ids of the records that it visits.
struct Evidence<'a>(&'a mut Vec<EvidenceId>);

impl Visitor for Evidence<'_> {
    fn record<D: FactData>(&mut self, _: &Section, record: &Record<D>) -> Result<(), String> {
        self.0.extend(record.evidence_ids.iter().cloned());
        Ok(())
    }
}

impl Visitor for Pass<'_> {
    fn record<D: FactData>(&mut self, section: &Section, record: &Record<D>) -> Result<(), String> {
        let view = View::new(record);
        if !view
            .evidence_ids
            .iter()
            .all(|id| self.envelope.evidence_ids.contains(id.as_str()))
        {
            return Err("dangling source evidence reference".to_owned());
        }
        envelope_class(section, view.evidence_class)?;
        if UNCHECKED_KINDS.contains(&view.kind) {
            return Err(format!(
                "the store does not check {} records yet",
                view.kind
            ));
        }
        if let Some(field) = view.unchecked() {
            return Err(format!("the store does not check the field {field} yet"));
        }
        self.construct(&view)?;
        base_declarations(&view, section)?;
        self.index(&view, section)?;
        if !matches!(section, Section::Unknowns(_)) {
            let imports = matches!(section, Section::Imports(_));
            self.modules
                .bind(&view, imports, &self.envelope.selected_inputs)?;
        }
        self.position += 1;
        Ok(())
    }
}

impl Pass<'_> {
    fn member_inventories(&self) -> Result<(), String> {
        for Inventory {
            owner,
            kind,
            declared,
            attributes,
        } in &self.inventories
        {
            let actual = match kind {
                MemberKind::Method => self.methods.get(owner).cloned().unwrap_or_default(),
                MemberKind::Attribute => {
                    let ids = attributes.as_ref().ok_or(
                        "member inventory needs explicit attribute declarations".to_owned(),
                    )?;
                    let set = unique(ids.iter().map(String::as_str), "member inventory attribute")?;
                    set.into_iter().map(str::to_owned).collect()
                }
            };
            if &actual != declared {
                return Err("member inventory identities disagree with their owner".to_owned());
            }
        }
        Ok(())
    }

    fn gaps(&self, sections: &[Section]) -> Result<(), String> {
        let named_routes = crate::validation::named_routes(self.facts);
        if named_routes {
            let sites = sections.iter().filter_map(GapFact::records).flatten();
            for gap in sites.filter(|gap| matches!(gap.data, GapFact::SourceResolutionGap(_))) {
                self.modules.pair_site(gap)?;
            }
        }
        for gap in &self.facts.coverage.gaps {
            let view = View::new(gap);
            envelope_class(&Section::Unknowns(Vec::new()), view.evidence_class)?;
            let place = self.places.get(gap.id.as_str());
            let same = place.is_some_and(|(section, index)| match &sections[*section] {
                Section::Unknowns(records) => records.get(*index) == Some(gap),
                _ => false,
            });
            if !same {
                return Err("coverage gap must reference its source UNKNOWN record".to_owned());
            }
            if named_routes
                && matches!(&gap.data, GapFact::CollectionGap(data)
                if data.resolution_dimension == Some(ResolutionDimension::RuntimeEffects))
            {
                self.modules.pair_site(gap)?;
            } else {
                let effects = self.envelope.features.contains(SCRIPT_FEATURE);
                self.modules
                    .effect_gap(&view, sections, &self.places, effects)?;
            }
        }
        Ok(())
    }

    fn import_targets(&self) -> Result<(), String> {
        let ids = self
            .facts
            .imports
            .iter()
            .map(|target| target.import_id().as_str());
        let targets = unique(ids, "import target")?;
        let imports: HashSet<&str> = self.imports.keys().map(String::as_str).collect();
        if targets != imports {
            return Err("each import needs exactly one typed target".to_owned());
        }
        for target in &self.facts.imports {
            let (module, package) = &self.imports[target.import_id().as_str()];
            self.modules.target(
                target,
                module.as_deref(),
                package.as_deref(),
                self.facts.coverage.full_scope,
                &self.envelope.inputs,
            )?;
        }
        Ok(())
    }
}

/// The record checks.
pub(crate) fn records(facts: &Facts, envelope: &Envelope<'_>) -> Result<(), String> {
    let mut pass = Pass {
        facts,
        envelope,
        modules: Modules::of(facts)?,
        section: 0,
        position: 0,
        places: HashMap::new(),
        fact_refs: Vec::new(),
        methods: HashMap::new(),
        inventories: Vec::new(),
        imports: HashMap::new(),
        effects: false,
    };
    for (index, section) in facts.sections.iter().enumerate() {
        crate::record_identity::validate(section)?;
        (pass.section, pass.position) = (index, 0);
        visit(section, 0, section.len(), &mut pass)?;
    }
    let known =
        |id: &String| pass.places.contains_key(id) || envelope.file_ids.contains(id.as_str());
    if !pass.fact_refs.iter().all(known) {
        return Err("dangling source fact reference".to_owned());
    }
    if pass.effects && !envelope.features.contains(SCRIPT_FEATURE) {
        return Err("script effects require the registered TypeScript script profile".to_owned());
    }
    pass.member_inventories()?;
    pass.gaps(&facts.sections)?;
    pass.import_targets()?;
    Ok(())
}
