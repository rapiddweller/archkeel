// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `no_component_cycles` at component and at module level (slice S7, AD-384).
//!
//! Reference engine: `check/evaluation/rules.py` `_component_cycle_violations` and
//! `_module_cycle_violations` (AD-98). A component rule reports each component cycle that has a
//! member in its scope; a module rule reports each module cycle that has a member owned by a
//! component of its scope. The row cites each import between two members.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use archkeel_contract::{CycleLevel, NoComponentCycles};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::{cycle_path, ComponentCycle, ComponentId, Import, Level, Link, Model};

use crate::violation::{CycleStep, Cyclic, Violation};

/// The violations of a `no_component_cycles` rule.
pub(crate) fn check(
    id: &str,
    rule: &NoComponentCycles,
    model: &Model,
    component_cycles: &OnceCell<Vec<ComponentCycle>>,
) -> Vec<Violation> {
    let in_scope = |label: &str| {
        rule.components()
            .as_ref()
            .is_none_or(|labels| labels.iter().any(|l| l.as_text() == label))
    };
    let mut found: Vec<Violation> = match rule.level() {
        CycleLevel::Component => component_cycles
            .get_or_init(|| archkeel_model::cycles_of_components(model))
            .iter()
            .filter(|cycle| cycle.members().iter().any(|label| in_scope(label)))
            .map(|cycle| {
                let path = steps(model, cycle.links(), |label| model.component(label));
                cyclic(id, cycle.members(), &cycle.imports(model), None, path)
            })
            .collect(),
        CycleLevel::Module => {
            let scope: Vec<_> = model
                .contract()
                .components()
                .iter()
                .filter(|component| in_scope(component.label().as_text()))
                .collect();
            let imports = model.graph().imports();
            let owners = model.module_owners();
            let known: BTreeSet<&str> = model
                .graph()
                .module_rows()
                .map(|(_, module)| module.name())
                .collect();
            model
                .graph()
                .cycles()
                .iter()
                .filter(|cycle| cycle.level() == Level::Module)
                .filter(|cycle| {
                    rule.components().is_none()
                        || cycle
                            .members()
                            .iter()
                            .any(|member| scope.iter().any(|c| archkeel_model::claims(c, member)))
                })
                .map(|cycle| {
                    let members: BTreeSet<&str> =
                        cycle.members().iter().map(String::as_str).collect();
                    let mut cited: BTreeSet<&str> = BTreeSet::new();
                    let proof: BTreeSet<&str> =
                        cycle.imports().iter().map(String::as_str).collect();
                    let is_known = |name: &str| known.contains(name);
                    let inside: Vec<(usize, &Import, &str)> = imports
                        .iter()
                        .enumerate()
                        .filter_map(|(index, import)| {
                            let target = model.semantic_target(import, is_known)?;
                            let ends = [import.source_module(), target];
                            (ends.iter().all(|end| members.contains(end))
                                && ends[0] != ends[1]
                                && proof.contains(import.id())
                                && cited.insert(import.id()))
                            .then_some((index, import, target))
                        })
                        .collect();
                    let closing: Vec<&Import> =
                        inside.iter().map(|(_, import, _)| *import).collect();
                    let links: Vec<Link> = inside
                        .iter()
                        .map(|(index, import, target)| {
                            (
                                *index,
                                import.source_module().to_owned(),
                                (*target).to_owned(),
                            )
                        })
                        .collect();
                    let edges: BTreeSet<[String; 2]> = inside
                        .iter()
                        .map(|(_, import, target)| {
                            [import.source_module(), *target].map(str::to_owned)
                        })
                        .collect();
                    cyclic(
                        id,
                        cycle.members(),
                        &closing,
                        Some(edges.into_iter().collect()),
                        steps(model, &links, |module| owners.get(module).copied()),
                    )
                })
                .collect()
        }
    };
    found.sort_by(|a, b| a.id().cmp(b.id()));
    found
}

/// One cycle violation: `stable_id("VIO", rule, *members)`, the cited imports and, for a module
/// cycle, its edges.
fn cyclic(
    rule: &str,
    members: &[String],
    imports: &[&Import],
    edges: Option<Vec<[String; 2]>>,
    path: Vec<CycleStep>,
) -> Violation {
    let mut parts = vec![Part::Text(rule)];
    parts.extend(members.iter().map(|member| Part::Text(member)));
    let (facts, evidence, _) = cited(imports.iter().copied());
    Violation::Cycle(Box::new(Cyclic {
        id: stable_id("VIO", &parts),
        rule: rule.to_owned(),
        members: members.to_vec(),
        facts,
        evidence,
        edges,
        path,
    }))
}

/// The sorted ids of some imports and the sorted evidence of them, with each repeat.
fn cited<'a>(imports: impl Iterator<Item = &'a Import>) -> (Vec<String>, Vec<String>, bool) {
    let (mut facts, mut evidence) = (Vec::new(), Vec::new());
    let mut declared_only = true;
    for import in imports {
        declared_only &= import.declared();
        facts.push(import.id().to_owned());
        evidence.extend(import.evidence().iter().cloned());
    }
    facts.sort();
    evidence.sort();
    let possible = declared_only && !Vec::is_empty(&facts);
    (facts, evidence, possible)
}

/// The ordered path through a cycle, from the links between its members (AD-484). The model finds
/// the path; this function attaches the original import and component IDs.
fn steps(
    model: &Model,
    links: &[Link],
    assigned: impl Fn(&str) -> Option<ComponentId>,
) -> Vec<CycleStep> {
    let mut members: Vec<String> = links
        .iter()
        .flat_map(|(_, from, to)| [from.clone(), to.clone()])
        .collect();
    members.sort();
    members.dedup();
    let imports = model.graph().imports();
    let component_of = |name: &str| -> Option<String> {
        Some(
            model
                .component_by_id(assigned(name)?)?
                .id()
                .as_text()
                .to_owned(),
        )
    };
    cycle_path(&members, links)
        .into_iter()
        .map(|step| {
            let (facts, evidence, possible) =
                cited(step.imports.iter().filter_map(|&i| imports.get(i)));
            CycleStep {
                possible,
                from_component: component_of(&step.from),
                to_component: component_of(&step.to),
                from: step.from,
                to: step.to,
                imports: facts,
                evidence,
            }
        })
        .collect()
}

#[cfg(test)]
#[test]
fn cycle_origin_needs_a_closed_path_with_source_evidence() {
    use crate::EvidenceOrigin;

    let hop = |from: &str, to: &str| CycleStep {
        possible: false,
        from: from.to_owned(),
        to: to.to_owned(),
        from_component: None,
        to_component: None,
        imports: vec![format!("IMP-{from}")],
        evidence: vec![format!("EVD-{from}")],
    };
    let mut cycle = Cyclic {
        id: "VIO-cycle".to_owned(),
        rule: "NO-CYCLES".to_owned(),
        members: vec!["a".to_owned(), "b".to_owned()],
        facts: Vec::new(),
        evidence: Vec::new(),
        edges: None,
        path: vec![hop("a", "b"), hop("b", "a")],
    };
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Observed);
    cycle.path[1].possible = true;
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Declared);
    cycle.path[1].evidence.clear();
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Unspecified);
    cycle.path.pop();
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Unspecified);
    cycle.path.clear();
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Unspecified);
}
