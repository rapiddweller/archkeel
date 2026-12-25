// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The UNKNOWN gap that a source collector writes: the one typed way to build it (AD-345).
//!
//! A statement collector (TypeScript, Rust) names a gap by its reason, the module it concerns and
//! the evidence that it cites. The id is the `stable_id` of the producer, so the same reason, the
//! same evidence and the same module give one record.

use crate::data::gap_data::GapData;
use crate::data::GapEffect;
use crate::identity::{stable_id, Part};
use crate::ids::{EvidenceId, FactId, ModuleName};
use crate::record::Record;
use crate::sections::GapFact;
use crate::type_reach::{FactsRefusal, RefusalCause};
use crate::vocab::{Area, EvidenceClass, ResolutionDimension};

impl GapData {
    /// The data of a gap with a reason and a module, and no other field.
    pub fn at(reason: &str, module: &str) -> Self {
        Self {
            own_state_write: false,
            runtime_site: None,
            runtime_site_kind: None,
            code: None,
            browser_member: None,
            dispatch: false,
            no_name_route: false,
            namespace: None,
            import_system: false,
            runtime_hazard: false,
            window_inventory_incomplete: false,
            reason: Some(reason.to_owned()),
            module: Some(ModuleName::new(module)),
            resolution_dimension: None,
            annotation: None,
            attribute: None,
            file: None,
            function: None,
            line: None,
            message: None,
            parameter: None,
            path: None,
            source_module: None,
            under_type_checking: None,
            effect: None,
            trojan_horse: None,
        }
    }
}

impl GapFact {
    /// A gap of the collection: a file, a scan root or a construct that the scan cannot read.
    pub fn collection(reason: &str, module: &str) -> Self {
        GapFact::CollectionGap(GapData::at(reason, module))
    }

    /// A gap of the resolution of imports: what the import leaves unknown is its target.
    pub fn resolution(reason: &str, module: &str) -> Self {
        let mut data = GapData::at(reason, module);
        data.resolution_dimension = Some(ResolutionDimension::Imports);
        GapFact::SourceResolutionGap(data)
    }
}

/// The subject of the gap of missing compiler facts, and a part of its id. The value is the word of the removed
/// premise; the gap ids of saved baselines hold it, so it stays (AD-3426).
const SUBJECT: &str = "rust_type_reach";

impl Record<GapFact> {
    /// A gap can cite both source evidence and the facts that led to it.
    pub fn linked_gap(
        id: FactId,
        area: Area,
        title: String,
        subjects: Vec<String>,
        evidence_ids: Vec<EvidenceId>,
        fact_ids: Vec<FactId>,
        data: GapFact,
    ) -> Self {
        Self {
            id,
            evidence_class: EvidenceClass::Unknown,
            area,
            title,
            subjects,
            evidence_ids,
            fact_ids,
            data,
        }
    }

    /// A missing set of compiler facts. Only the typed cause, subject and site identify it.
    pub fn compiler_facts_refusal(refusal: &FactsRefusal) -> Self {
        let cause = refusal.cause.as_str();
        let mut parts = vec![
            Part::Text("compiler_facts_refusal"),
            Part::Text(SUBJECT),
            Part::Text(cause),
        ];
        parts.extend(refusal.site.as_deref().map(Part::Text));
        let id = stable_id("UNKNOWN", &parts);
        let mut data = GapData::at(cause, "");
        // A denied build leaves module code and edges unproven. The source scan
        // measures file layout independently and reports its own gaps (AD-4406).
        if refusal.cause == RefusalCause::OperatorNotAllowed {
            data.effect = Some(GapEffect::EveryModule);
        }
        let gap = GapFact::CollectionGap(data);
        let title = format!(
            "The compiler type-reach facts are unavailable: {}. Each trait-impl, destructor and receiver gap stays (AD-1047).",
            refusal.message
        );
        let mut record = Self::unknown(FactId::new(id), &title, None, "", gap);
        record.subjects.push(
            refusal
                .site
                .as_ref()
                .map_or_else(|| SUBJECT.to_owned(), |site| format!("{SUBJECT} ({site})")),
        );
        record
    }

    /// The UNKNOWN record of a gap. An empty module is no subject, and no evidence is no id.
    pub fn unknown(
        id: FactId,
        reason: &str,
        evidence: Option<&str>,
        module: &str,
        gap: GapFact,
    ) -> Self {
        Self::linked_gap(
            id,
            Area::Source,
            reason.to_owned(),
            Some(module)
                .filter(|m| !m.is_empty())
                .map(str::to_owned)
                .into_iter()
                .collect(),
            evidence.map(EvidenceId::new).into_iter().collect(),
            Vec::new(),
            gap,
        )
    }

    /// The UNKNOWN record of a gap, with its id: the `stable_id` of the reason, the evidence and
    /// the module, so the same three give one record.
    pub fn unknown_gap(
        reason: &str,
        evidence: Option<&str>,
        module: &str,
        gap: GapFact,
    ) -> (String, Self) {
        let mut parts = vec![Part::Text(reason)];
        parts.extend(evidence.map(Part::Text));
        parts.push(Part::Text(module));
        let id = stable_id("UNKNOWN", &parts);
        let record = Self::unknown(FactId::new(id.clone()), reason, evidence, module, gap);
        (id, record)
    }
}

#[cfg(test)]
#[path = "../tests/unit/gap_tests.rs"]
mod tests;
