// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assemble one system frame from evaluated scans before serialization.

use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};

use archkeel_collect::{System, SystemPart};
use archkeel_eval::Conformity;
use archkeel_report::{Explain, PartRuling, RulePublication, RuleReasons, Topology};
use serde::Serialize;
use serde_json::{Map, Value};

use super::collection_frame::{Verification, VerificationBinding};
use super::frame_parts::{ContractCheck, ReplyCheck, SelfTest, UnsupportedParts, ENGINE};
use super::{
    Collect, EvaluatedScan, InterfaceProvenance, InterfaceRow, PartRow, Parts, SystemFrame,
};

#[derive(Serialize)]
struct SystemPublication<'a> {
    protocol: &'static str,
    status: Conformity,
    scope: &'a str,
    #[serde(flatten)]
    binding: VerificationBinding<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    premise: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    excluded_sources: Vec<String>,
    #[serde(flatten)]
    parts: Parts,
    #[serde(flatten)]
    rules: RulePublication,
}

/// Join evaluated scans in system document order and serialize the result once.
pub(crate) fn join(
    system: &System,
    scans: Vec<EvaluatedScan>,
    topology: bool,
) -> Result<Map<String, Value>, String> {
    if scans.len() != system.parts.len() || scans.is_empty() {
        return Err("system: each part must have exactly one verification".to_owned());
    }
    let names = || scans.iter().filter_map(|scan| scan.system_names.as_ref());
    unique(names().flat_map(|part| &part.components), |id| {
        format!("system: two parts name the component {id}")
    })?;
    for (part, scan) in system.parts.iter().zip(&scans) {
        if let Some(names) = &scan.system_names {
            unique(names.modules.iter(), |id| {
                format!("system: the part {} repeats the module {id}", part.id)
            })?;
        }
    }
    let outcome = archkeel_eval::decide_system(scans.iter().map(|scan| {
        (
            Some(scan.verification.status),
            Some(scan.verification.scope.as_ref().copied()),
        )
    }));
    let scope = outcome
        .scope
        .ok_or("system: the verification scope is missing")?
        .map_err(String::clone);
    let status = outcome.status;
    let part_statuses = outcome.parts;
    let digest = archkeel_facts::identity::sha256_hex(&system.document.1);
    let mut joined = Assembly::new(digest.clone());
    for ((part, scan), status) in system.parts.iter().zip(scans).zip(part_statuses) {
        joined.add_part(part, scan, status, scope.is_ok())?;
    }
    joined.finish(system, status, scope, topology)
}

fn unique<'a>(
    ids: impl Iterator<Item = &'a String>,
    duplicate: impl Fn(&str) -> String,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(duplicate(id));
        }
    }
    Ok(())
}

struct Assembly {
    parts: Parts,
    rules: RulePublication,
    unsupported: BTreeMap<String, String>,
    rows: Vec<PartRow<Conformity>>,
    topologies: Vec<(String, Option<Topology>)>,
    explanations: Vec<Explain>,
    coverage: Vec<super::collection_frame::ScopedCoverage>,
    premises: Vec<String>,
    excluded_sources: Vec<String>,
}

impl Assembly {
    fn new(contract_digest: String) -> Self {
        Self {
            parts: Parts {
                explorer: Vec::new(),
                measures: None,
                measures_state: None,
                file_sizes: BTreeMap::new(),
                topology: None,
                explain: None,
                rule_rationales: BTreeMap::new(),
                engine: ENGINE,
                sections: BTreeMap::new(),
                unsupported: UnsupportedParts {
                    rules: None,
                    parts: BTreeMap::new(),
                    sections: BTreeMap::new(),
                    report: None,
                },
                self_test: SelfTest {
                    contract: ContractCheck::Rules(BTreeMap::new()),
                    reply: ReplyCheck::Files(0),
                    collect: None,
                    parts: Vec::new(),
                },
                locations: BTreeMap::new(),
                collection_gaps: Vec::new(),
                contract_digest,
                gaps: Vec::new(),
                baseline: None,
                system: None,
                part_of: None,
            },
            rules: RulePublication::default(),
            unsupported: BTreeMap::new(),
            rows: Vec::new(),
            topologies: Vec::new(),
            explanations: Vec::new(),
            coverage: Vec::new(),
            premises: Vec::new(),
            excluded_sources: Vec::new(),
        }
    }

    fn add_part(
        &mut self,
        part: &SystemPart,
        scan: EvaluatedScan,
        status: Conformity,
        complete: bool,
    ) -> Result<(), String> {
        let report = scan.ruling.into_system_part();
        let mut metadata = scan.parts;
        if complete
            && scan.verification.status == Conformity::Unknown
            && !report.rules.has_explanation()
            && report.unsupported.is_empty()
            && metadata.gaps.is_empty()
            && metadata.collection_gaps.is_empty()
        {
            return Err(format!(
                "system: the part {} is UNKNOWN without an explaining row",
                part.id
            ));
        }
        let profile =
            metadata
                .self_test
                .collect
                .as_ref()
                .map(|Collect::Derived { request, .. }| {
                    request.resolver.language().as_str().to_owned()
                });
        self.add_ruling(part, status, profile, report, &mut metadata)?;
        self.coverage.extend(scan.verification.coverage);
        self.topologies
            .push((part.id.clone(), metadata.topology.take()));
        self.explanations.extend(metadata.explain.take());
        self.add_metadata(part, metadata)
    }

    fn add_ruling(
        &mut self,
        part: &SystemPart,
        status: Conformity,
        profile: Option<String>,
        report: PartRuling,
        metadata: &mut Parts,
    ) -> Result<(), String> {
        self.rows.push(PartRow {
            id: part.id.clone(),
            title: part.title.clone(),
            config: part.config.clone(),
            responsibilities: part.responsibilities.clone(),
            forbidden_responsibilities: part.forbidden_responsibilities.clone(),
            provides: part.provides.clone(),
            profile,
            status,
            rules: report.rules.rule_ids().cloned().collect(),
            rust_indirect_calls: report.rust_indirect_calls,
            platform_coverage: (!report.platform_coverage.is_empty())
                .then_some(report.platform_coverage),
        });
        self.rules.add_part(report.rules)?;
        self.excluded_sources.extend(report.excluded_sources);
        if let Some(premise) = report.premise.filter(|text| !self.premises.contains(text)) {
            self.premises.push(premise);
        }
        self.add_gaps(&part.id, report.unsupported, &mut metadata.gaps)?;
        Ok(())
    }

    fn add_gaps(
        &mut self,
        part: &str,
        unsupported: RuleReasons,
        gaps: &mut Vec<crate::baseline_frame::GapRow>,
    ) -> Result<(), String> {
        match unsupported {
            RuleReasons::Each(reasons) => {
                disjoint(&mut self.unsupported, reasons, "unsupported.rules")?;
            }
            RuleReasons::All(reason) => {
                self.parts.unsupported.parts.insert(part.to_owned(), reason);
                for gap in &mut *gaps {
                    gap.part = Some(part.to_owned());
                }
            }
        }
        self.parts.gaps.append(gaps);
        Ok(())
    }

    fn add_metadata(&mut self, part: &SystemPart, metadata: Parts) -> Result<(), String> {
        let joined = &mut self.parts;
        for mut explorer in metadata.explorer {
            explorer.set_part(part.id.clone());
            joined.explorer.push(explorer);
        }
        disjoint(
            &mut joined.rule_rationales,
            metadata.rule_rationales,
            "rule_rationales",
        )?;
        disjoint(&mut joined.file_sizes, metadata.file_sizes, "file_sizes")?;
        for (id, place) in metadata.locations {
            match joined.locations.entry(id) {
                Entry::Vacant(slot) => {
                    slot.insert(place);
                }
                Entry::Occupied(slot) if slot.get() == &place => {}
                Entry::Occupied(slot) => {
                    return Err(format!(
                        "system: the evidence {} names two places",
                        slot.key()
                    ))
                }
            }
        }
        for (section, rows) in metadata.sections {
            joined.sections.entry(section).or_default().extend(rows);
        }
        for mut gap in metadata.collection_gaps {
            gap.part = Some(part.id.clone());
            joined.collection_gaps.push(gap);
        }
        joined
            .unsupported
            .sections
            .extend(metadata.unsupported.sections);
        if joined.unsupported.report.is_none() {
            joined.unsupported.report = metadata.unsupported.report;
        }
        join_self_test(&mut joined.self_test, metadata.self_test)
    }

    fn finish(
        mut self,
        system: &System,
        status: Conformity,
        scope: Result<(), String>,
        topology: bool,
    ) -> Result<Map<String, Value>, String> {
        let digest = &self.parts.contract_digest;
        let Some(Collect::Derived { contract_files, .. }) = &mut self.parts.self_test.collect
        else {
            return Err("system: no part ran the collector".to_owned());
        };
        contract_files.insert(system.document.0.clone(), digest.clone());
        self.parts.system = Some(describe(system, digest, scope.is_ok(), self.rows));
        self.parts.unsupported.rules = Some(RuleReasons::Each(self.unsupported));
        let verification = Verification {
            status,
            scope,
            coverage: self.coverage,
        };
        let open = verification.scope.as_ref().err().map(String::as_str);
        if topology {
            self.parts.topology = Topology::join(self.topologies, open);
        }
        self.parts.explain = Explain::join(self.explanations);
        let published = SystemPublication {
            protocol: "archkeel-core-frame-2",
            status,
            scope: open.unwrap_or("complete"),
            binding: verification.binding(),
            premise: joined_premise(&self.premises),
            excluded_sources: self.excluded_sources,
            parts: self.parts,
            rules: self.rules,
        };
        let Value::Object(frame) =
            serde_json::to_value(published).map_err(|error| error.to_string())?
        else {
            return Err("system: publication is not an object".to_owned());
        };
        Ok(frame)
    }
}

fn join_self_test(joined: &mut SelfTest, part: SelfTest) -> Result<(), String> {
    if let ContractCheck::Rules(existing) = &mut joined.contract {
        match part.contract {
            ContractCheck::Rules(rules) => existing.extend(rules),
            other => joined.contract = other,
        }
    }
    if let ReplyCheck::Files(existing) = &mut joined.reply {
        match part.reply {
            ReplyCheck::Files(count) => {
                *existing = existing
                    .checked_add(count)
                    .ok_or("system: file count overflow")?
            }
            other => joined.reply = other,
        }
    }
    if let Some(Collect::Derived {
        request,
        contract_files,
        ..
    }) = part.collect
    {
        match &mut joined.collect {
            Some(Collect::Derived {
                contract_files: all,
                ..
            }) => all.extend(contract_files),
            None => {
                joined.collect = Some(Collect::Derived {
                    request,
                    contract_files,
                    target: None,
                })
            }
        }
    }
    Ok(())
}

fn disjoint<T>(
    target: &mut BTreeMap<String, T>,
    source: BTreeMap<String, T>,
    kind: &str,
) -> Result<(), String> {
    for (id, row) in source {
        if target.insert(id.clone(), row).is_some() {
            return Err(format!("system: two parts name the rule {id} ({kind})"));
        }
    }
    Ok(())
}

fn joined_premise(premises: &[String]) -> Option<String> {
    let (last, prefixes) = premises.split_last()?;
    Some(
        prefixes
            .iter()
            .map(|text| text.trim_end_matches('.'))
            .chain(std::iter::once(last.as_str()))
            .collect::<Vec<_>>()
            .join("; "),
    )
}

fn describe(
    system: &System,
    digest: &str,
    scope_complete: bool,
    parts: Vec<PartRow<Conformity>>,
) -> SystemFrame<Conformity> {
    SystemFrame {
        title: system.title.clone(),
        document: system.document.0.clone(),
        scope_complete: Some(scope_complete),
        parts,
        interfaces: system
            .interfaces
            .iter()
            .map(|i| InterfaceRow {
                id: i.id.clone(),
                source: i.source.clone(),
                target: i.target.clone(),
                title: i.title.clone(),
                schema: i.schema.clone(),
                provenance: InterfaceProvenance::Declared {
                    document: system.document.0.clone(),
                    contract_digest: digest.to_owned(),
                    declaration_id: i.id.clone(),
                },
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
