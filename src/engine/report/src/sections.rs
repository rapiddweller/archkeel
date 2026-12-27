// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `Sections` request: the rows of each requested section, or the reason that it has none.
//! The evaluator gives the violations, sorted by id (AD-360). Topology rows need no contract.

use std::collections::BTreeMap;

use archkeel_eval::{Cited, Cyclic, Layered, Outcome, Violation};
use archkeel_model::{Graph, Model, Reason};
use serde_json::{json, Value};

use crate::requested_sections::Section;

#[cfg(test)]
#[path = "../tests/unit/interface_row_tests.rs"]
mod interface_row_tests;
/// One requested section and its rows or the reason that it has none.
pub type SectionAnswer = (Section, Result<Vec<Value>, String>);

/// Project the sections requested by the harness from the available derivation.
pub fn answer_sections(
    (graph, model): (Result<&Graph, Reason>, Result<&Model, Reason>),
    outcomes: &[Outcome],
    sections: &[Section],
) -> Vec<SectionAnswer> {
    // Each section has its rows built one time, also when a caller names it again.
    let mut unique: Vec<Section> = Vec::with_capacity(sections.len());
    for &section in sections {
        if !unique.contains(&section) {
            unique.push(section);
        }
    }
    unique
        .into_iter()
        .map(|section| {
            let graph_rows = graph
                .clone()
                .map(|graph| crate::topology::rows(graph, section));
            let rows = match (graph_rows, model.clone()) {
                (Ok(Some(rows)), _) => Ok(rows),
                (Err(reason), _) if section.is_topology() => Err(reason.to_string()),
                _ if section == Section::Violations
                    && (model.is_ok() || outcomes.iter().any(|o| !o.violations().is_empty())) =>
                {
                    Ok(violation_rows(outcomes))
                }
                (_, Ok(_)) => Err(section.unavailable()),
                (_, Err(reason)) => Err(reason.to_string()),
            };
            (section, rows)
        })
        .collect()
}
/// Separate the projected rows from reasons for unavailable sections.
pub fn split_sections(
    answers: Vec<SectionAnswer>,
) -> (
    BTreeMap<&'static str, Vec<Value>>,
    BTreeMap<&'static str, String>,
) {
    let mut rows = BTreeMap::new();
    let mut reasons = BTreeMap::new();
    for (section, answer) in answers {
        match answer {
            Ok(found) => {
                rows.insert(section.name(), found);
            }
            Err(reason) => {
                reasons.insert(section.name(), reason);
            }
        }
    }
    (rows, reasons)
}
fn violation_rows(outcomes: &[Outcome]) -> Vec<Value> {
    let mut violations: Vec<&Violation> = outcomes
        .iter()
        .flat_map(|outcome| outcome.violations())
        .collect();
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    violations.into_iter().map(row).collect()
}
/// The 2.9 row of a violation (`classified` in `ir/source_records.py`).
fn row(violation: &Violation) -> Value {
    match violation {
        Violation::SignatureMismatch(found) => record(
            [&found.id, &found.rule],
            Some(&found.id),
            &found.evidence,
            ["signatures", "signature_mismatch"],
            &[&found.operation],
            json!({"component": found.component, "operation": found.operation, "place": found.place,
                   "declared": found.declared, "observed": found.observed}),
        ),
        Violation::Limit(found) => record(
            [&found.id, &found.rule],
            Some(&found.id),
            &[],
            ["source", "limit"],
            &[&found.path],
            json!({"path": found.path, "metric": found.metric, "unit": found.unit, "value": found.value, "max": found.max, "limit_scope": found.limit_scope, "largest_files": found.largest_files}),
        ),
        Violation::Unassigned {
            id,
            rule,
            source,
            name,
            fact_id,
            evidence,
            ..
        } => record(
            [id, rule],
            Some(fact_id),
            std::slice::from_ref(evidence),
            ["components", "complete_assignment"],
            &[name],
            json!({"source": source, "module": name}),
        ),
        Violation::NotAllowedChild {
            id,
            rule,
            root,
            child,
            allowed,
            fact_id,
            evidence,
            ..
        } => record(
            [id, rule],
            Some(fact_id),
            std::slice::from_ref(evidence),
            ["module_topology", "root_layout"],
            &[child],
            json!({"root": root, "child": child, "allowed_children": allowed}),
        ),
        // The frame record keeps its fields; the finding text and the `EcosystemUnnamed`
        // hold of the rule carry the readings of an open rule (#3055).
        Violation::OutsideScope {
            id,
            rule,
            dependency,
            cited,
            readings: _,
        } => import_record(
            [id, rule],
            cited,
            "external_dependency_scope",
            json!({"dependency": dependency}),
        ),
        Violation::Undeclared {
            id,
            rule,
            source,
            dependency,
            cited,
            readings: _,
        } => import_record(
            [id, rule],
            cited,
            "complete_external_scope",
            json!({"source": source, "dependency": dependency}),
        ),
        Violation::PrivateImport { .. }
        | Violation::Publication(_)
        | Violation::Forbidden { .. }
        | Violation::Peer { .. }
        | Violation::Unrequired { .. } => direction_record(violation),
        Violation::OuterLayer(layered) => layer_record(layered),
        Violation::Cycle(cyclic) => cycle_record(cyclic),
        Violation::Construct(row) => crate::construct::construct_row(row),
        Violation::UnusedPublic(found) => {
            let data = json!({"module": found.module, "name": found.name, "item_kind": found.kind});
            let subjects = [found.module.as_str(), found.name.as_str()];
            record(
                [&found.id, &found.rule],
                Some(found.fact_id.as_str()),
                &found.evidence,
                ["source", "unused_public"],
                &subjects,
                data,
            )
        }
    }
}
/// A `no_component_cycles` record (slice S7, AD-384): a component cycle has the kind of its rule
/// and the members; a module cycle has the kind `module_cycle` and its edges.
fn cycle_record(cyclic: &Cyclic) -> Value {
    let Cyclic {
        id,
        rule,
        members,
        facts,
        evidence,
        edges,
        path: _,
    } = cyclic;
    let (kind, data) = match edges {
        None => ("no_component_cycles", json!({"members": members})),
        Some(edges) => ("module_cycle", json!({"members": members, "edges": edges})),
    };
    let mut subjects: Vec<&str> = members
        .iter()
        .map(String::as_str)
        .filter(|m| !m.is_empty())
        .collect();
    subjects.sort_unstable();
    json!({
        "id": id,
        "evidence_class": "VIOLATION",
        "area": "cycles",
        "kind": kind,
        "subjects": subjects,
        "evidence_ids": evidence,
        "rule_ids": [rule],
        "fact_ids": facts,
        "provenance": [],
        "data": data,
    })
}
fn direction_record(violation: &Violation) -> Value {
    match violation {
        Violation::PrivateImport {
            id,
            rule,
            cited,
            symbol,
            source_component,
            target_component,
            ..
        } => interface_record(
            [id, rule],
            cited,
            symbol.as_deref(),
            [source_component, target_component],
        ),
        Violation::Publication(found) => {
            let archkeel_eval::Published {
                id,
                rule,
                cited,
                name,
                component,
            } = found.as_ref();
            let target = format!("{}:{name}", cited.source_module());
            named_record(
                [id, rule],
                cited,
                ["api_surface", "interface_boundary"],
                &target,
                json!({"symbol": name, "source_component": component, "published": true}),
            )
        }
        Violation::Forbidden {
            id,
            rule,
            cited,
            symbol,
            under_type_checking,
            chain,
        } => {
            let target = target_name(cited, symbol.as_deref());
            named_record(
                [id, rule],
                cited,
                ["dependency_violations", "forbidden_dependency"],
                &target,
                json!({"symbol": symbol, "under_type_checking": under_type_checking,
                       "indirect": !chain.is_empty()}),
            )
        }
        Violation::Peer {
            id,
            rule,
            cited,
            source,
        } => import_record(
            [id, rule],
            cited,
            "sibling_isolation",
            json!({"source": source}),
        ),
        Violation::Unrequired {
            id,
            rule,
            cited,
            source_component,
            target_component,
            cause,
            symbol,
            ..
        } => import_record(
            [id, rule],
            cited,
            "complete_requires",
            json!({"source_component": source_component, "target_component": target_component,
                   "symbol": symbol, "cause": cause}),
        ),
        _ => row(violation),
    }
}
/// Cite the rule receipt and the contract file.
fn layer_record(layered: &Layered) -> Value {
    let Layered {
        id,
        rule,
        receipt,
        evidence,
        source_component,
        target_component,
        source_layer,
        target_layer,
        rationale,
    } = layered;
    json!({
        "id": id,
        "evidence_class": "VIOLATION",
        "area": "components",
        "kind": "layer_order",
        "subjects": sorted_subjects(&[source_component, target_component]),
        "evidence_ids": [evidence],
        "rule_ids": [rule],
        "fact_ids": [receipt],
        "provenance": [],
        "data": {"source_component": source_component, "target_component": target_component,
                 "source_layer": source_layer, "target_layer": target_layer,
                 "rationale": rationale},
    })
}
fn target_name(cited: &Cited, symbol: Option<&str>) -> String {
    [cited.target_module(), symbol.unwrap_or("")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}
fn interface_record(
    ids: [&str; 2],
    cited: &Cited,
    symbol: Option<&str>,
    components: [&str; 2],
) -> Value {
    let [source_component, target_component] = components;
    let target = target_name(cited, symbol);
    named_record(
        ids,
        cited,
        ["api_surface", "interface_boundary"],
        &target,
        json!({"symbol": symbol, "source_component": source_component, "target_component": target_component}),
    )
}
fn named_record(
    ids: [&str; 2],
    cited: &Cited,
    names: [&str; 2],
    target: &str,
    mut data: Value,
) -> Value {
    data["source_module"] = json!(cited.source_module());
    data["target_module"] = json!(cited.target_module());
    let [id, rule] = ids;
    record(
        [id, rule],
        cited.import(),
        cited.evidence(),
        names,
        &[cited.source_module(), target],
        data,
    )
}
fn import_record(ids: [&str; 2], cited: &Cited, kind: &str, data: Value) -> Value {
    named_record(
        ids,
        cited,
        ["dependency_violations", kind],
        cited.target_module(),
        data,
    )
}
fn record(
    ids: [&str; 2],
    fact_id: Option<&str>,
    evidence: &[String],
    names: [&str; 2],
    subjects: &[&str],
    data: Value,
) -> Value {
    let [id, rule] = ids;
    let [area, kind] = names;
    json!({
        "id": id,
        "evidence_class": "VIOLATION",
        "area": area,
        "kind": kind,
        "subjects": sorted_subjects(subjects),
        "evidence_ids": evidence,
        "rule_ids": [rule],
        "fact_ids": fact_id.into_iter().collect::<Vec<_>>(),
        "provenance": [],
        "data": data,
    })
}
/// `classified` drops an empty subject and sorts the others.
fn sorted_subjects<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let mut found: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !name.is_empty())
        .collect();
    found.sort_unstable();
    found
}
