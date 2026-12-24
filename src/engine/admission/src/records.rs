// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The record checks of `validate_source_facts` (AD-346): unique ids, dangling evidence and fact
//! references, the evidence class of each section, the construct capabilities, the member
//! inventories, the base declarations, the coverage gaps and the typed import targets.
//!
//! One pass reads each typed record through its `View` and keeps only small indexes. A field
//! that needs a Python source proof (`call_binding`, `numeric_operand`, ...) is refused: Admission
//! does not check that proof, so it must not pass it on.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{ConstructSupport, Facts, ResolutionFeature};
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::vocab::{
    EvidenceClass, InventoryStatus, MemberKind, ResolutionDimension, Status,
};
use archkeel_facts::{FactData, GapFact, IntoSection, Record, Section};

use crate::bindings::Site;
use crate::stored::{visit, Visitor};
use crate::validate::{unique, Envelope};
use crate::view::View;

/// The feature under which a reply states script effects and their gaps (AD-688: the feature,
/// which only a registered set can admit, is the condition; the profile adds nothing).
const SCRIPT_FEATURE: ResolutionFeature = ResolutionFeature::ScriptGlobals;

pub(crate) fn written_sites(facts: &Facts, envelope: &Envelope<'_>) -> Result<(), String> {
    let sites = facts
        .written_sites
        .iter()
        .flat_map(|written| &written.configurations)
        .flat_map(|configuration| &configuration.sites);
    for site in sites {
        if !envelope.evidence.contains_key(site.evidence.as_str()) {
            return Err(format!(
                "dangling source evidence reference: {}",
                site.evidence
            ));
        }
        envelope.observed(&site.source, Some(site.evidence.as_str()))?;
    }
    Ok(())
}

/// A limitation is evidence of reach and carries no trust. Check only its shape.
pub(crate) fn limitations(facts: &Facts, envelope: &Envelope<'_>) -> Result<(), String> {
    for limitation in facts.limitations.iter().flatten() {
        let place = (
            limitation.file.is_some(),
            limitation.line,
            limitation.column,
        );
        let shaped = !limitation.producer_version.is_empty()
            && !limitation.reason.trim().is_empty()
            && match place {
                (_, None, Some(_)) => false,
                (false, Some(_), _) => false,
                (_, line, column) => line.is_none_or(|n| n >= 1) && column.is_none_or(|n| n >= 0),
            };
        if !shaped {
            return Err(format!(
                "malformed {} limitation: {}",
                limitation.cause.producer(),
                limitation.reason
            ));
        }
        if let Some(id) = limitation
            .evidence_ids
            .iter()
            .find(|id| !envelope.evidence.contains_key(id.as_str()))
        {
            return Err(format!(
                "dangling source evidence reference: {}",
                id.as_str()
            ));
        }
    }
    Ok(())
}

/// Kinds whose proof is a Python check that Admission does not port yet.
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
    section: usize,
    position: usize,
    places: HashMap<String, (usize, usize)>,
    attributes: HashMap<String, String>,
    attribute_records: HashMap<String, Option<String>>,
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
        self.index_record_against_attributes(view, section)?;
        self.index_attributes(view)?;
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

    fn index_record_against_attributes(
        &mut self,
        view: &View<'_>,
        section: &Section,
    ) -> Result<(), String> {
        if !matches!(section, Section::Symbols(_)) || view.kind != "attribute" {
            if self.attributes.contains_key(view.id) {
                return Err(format!(
                    "attribute definition id {} collides with source record id",
                    view.id
                ));
            }
            return Ok(());
        }
        let parent = view.data.lexical_parent_id.map(str::to_owned);
        self.attribute_records
            .insert(view.id.to_owned(), parent.clone());
        if self
            .attributes
            .get(view.id)
            .is_some_and(|owner| parent.as_deref() != Some(owner.as_str()))
        {
            return Err(format!(
                "attribute definition id {} collides with source record id",
                view.id
            ));
        }
        Ok(())
    }

    fn index_attributes(&mut self, view: &View<'_>) -> Result<(), String> {
        let Some(items) = view.data.attribute_declarations else {
            return Ok(());
        };
        for item in items {
            let id = item.definition_id.as_str();
            if id.is_empty() {
                return Err("empty attribute definition id".to_owned());
            }
            if self.envelope.file_ids.contains(id) {
                return Err("file and attribute definition ids collide".to_owned());
            }
            let linked_attribute = self
                .attribute_records
                .get(id)
                .is_some_and(|parent| parent.as_deref() == Some(view.id));
            if self.places.contains_key(id) && !linked_attribute {
                return Err(format!(
                    "attribute definition id {id} collides with source record id"
                ));
            }
            if self
                .attributes
                .insert(id.to_owned(), view.id.to_owned())
                .is_some()
            {
                return Err(format!("duplicate attribute definition id {id}"));
            }
        }
        Ok(())
    }
}

impl Pass<'_> {
    /// The refusal of a record id that two records use: the id, the kind and the place of each
    /// record (`file:line` of its first evidence), so the user can find both.
    fn duplicate(&self, view: &View<'_>, (section, position): (usize, usize)) -> String {
        let place = |ids: &[EvidenceId]| {
            let found = ids
                .first()
                .and_then(|id| self.envelope.evidence.get(id.as_str()));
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
            .all(|id| self.envelope.evidence.contains_key(id.as_str()))
        {
            return Err("dangling source evidence reference".to_owned());
        }
        envelope_class(section, view.evidence_class)?;
        if UNCHECKED_KINDS.contains(&view.kind) {
            return Err(format!(
                "admission does not check {} records yet",
                view.kind
            ));
        }
        if let Some(field) = view.unchecked() {
            return Err(format!("admission does not check the field {field} yet"));
        }
        self.construct(&view)?;
        base_declarations(&view, section)?;
        self.index(&view, section)?;
        match section {
            Section::Unknowns(_) => {}
            Section::Imports(_) => self.envelope.bind(&view, Site::Import)?,
            _ => self.envelope.bind(&view, Site::Record)?,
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
            for gap in sites.filter(|gap| matches!(gap.payload(), GapFact::SourceResolutionGap(_)))
            {
                self.envelope.pair_site(gap)?;
            }
        }
        for gap in &self.facts.coverage.gaps {
            let view = View::new(gap);
            envelope_class(&Section::Unknowns(Vec::new()), view.evidence_class)?;
            let place = self.places.get(gap.fact_id().as_str());
            let same = place.is_some_and(|(section, index)| match &sections[*section] {
                Section::Unknowns(records) => records.get(*index) == Some(gap),
                _ => false,
            });
            if !same {
                return Err("coverage gap must reference its source UNKNOWN record".to_owned());
            }
            if named_routes
                && matches!(gap.payload(), GapFact::CollectionGap(data)
                if data.resolution_dimension == Some(ResolutionDimension::RuntimeEffects))
            {
                self.envelope.pair_site(gap)?;
            } else {
                let effects = self.envelope.features.contains(SCRIPT_FEATURE.as_str());
                self.envelope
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
            self.envelope.target(
                target,
                module.as_deref(),
                package.as_deref(),
                self.facts.coverage.full_scope,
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
        section: 0,
        position: 0,
        places: HashMap::new(),
        attributes: HashMap::new(),
        attribute_records: HashMap::new(),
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
    if pass.effects && !envelope.features.contains(SCRIPT_FEATURE.as_str()) {
        return Err(format!(
            "script effects require the registered resolution feature {}",
            SCRIPT_FEATURE.as_str()
        ));
    }
    pass.member_inventories()?;
    pass.gaps(&facts.sections)?;
    pass.import_targets()?;
    Ok(())
}
