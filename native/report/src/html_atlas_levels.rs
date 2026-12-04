// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The levels of the Explorer (AD-606): for the system and for each component, its children, the
//! observed imports between them, the declared requirements between them and the difference of the
//! two lists. An import counts for the two children that hold its modules; a requirement counts for
//! the two children that hold its components.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::atlas_tree::{Finding, Refs, Tree};
use super::frame::{module_key, Frame, Topology};
use super::status::Shown;

#[path = "html_atlas_component_edges.rs"]
mod component_edges;

/// One import between two modules of the topology.
struct Cell {
    source: usize,
    target: usize,
    owners: (Option<usize>, Option<usize>),
    count: usize,
    findings: Vec<usize>,
    static_import: bool,
    evidence: Vec<String>,
    facts: Vec<Value>,
    facts_incomplete: bool,
    locations: Vec<Value>,
}

/// The rows of the payload that the levels make, and the requirements of each node.
pub(super) struct Levels {
    pub(super) modules: Vec<Value>,
    pub(super) assignments: Vec<Value>,
    pub(super) cells: Vec<Value>,
    pub(super) rows: Vec<Value>,
    pub(super) deviations: Vec<Value>,
    pub(super) balance: Value,
    requires: BTreeMap<usize, Vec<(usize, usize)>>,
    used_by: BTreeMap<usize, Vec<(usize, usize, bool)>>,
}

impl Levels {
    /// The declared targets of a node at its level, with the observed imports of each.
    pub(super) fn requires(&self, node: usize) -> &[(usize, usize)] {
        self.requires.get(&node).map_or(&[], Vec::as_slice)
    }

    /// The nodes that import a node at its level, with the import sites of each.
    pub(super) fn used_by(&self, node: usize) -> Vec<Value> {
        self.used_by
            .get(&node)
            .map(|rows| {
                rows.iter()
                    .map(|(n, c, static_import)| json!([n, c, static_import]))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The imports between the modules of the topology.
fn cells(frame: &Frame, topology: &Topology, tree: &Tree, found: &[Finding]) -> Vec<Cell> {
    let index: BTreeMap<String, usize> = topology
        .modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.key(), i))
        .collect();
    let mut cells: Vec<Cell> =
        topology
            .edges
            .iter()
            .filter(|e| e.resolution == "resolved" && e.target_file.is_none())
            .filter_map(|e| {
                let part = e.part.as_deref();
                let pair = (module_key(part, &e.source), module_key(part, &e.target));
                let (source, target) = (*index.get(&pair.0)?, *index.get(&pair.1)?);
                let owners = (
                    tree.place.get(&pair.0).copied(),
                    tree.place.get(&pair.1).copied(),
                );
                Some(Cell {
                source,
                target,
                owners,
                count: e.count,
                findings: (0..found.len())
                    .filter(|f| found[*f].pair.as_ref() == Some(&pair))
                    .collect(),
                static_import: false,
                evidence: e.evidence.iter().map(|location| location.evidence_id.clone())
                    .filter(|id| !id.is_empty()).collect(),
                facts: component_edges::facts(frame, e),
                facts_incomplete: e.facts_truncated || e.origin_facts_complete == Some(false)
                    || e.evidence_total > e.evidence.len(),
                locations: e.evidence.iter().map(|location| json!({
                    "id": location.evidence_id, "path": location.path, "line": location.line
                })).collect(),
            })
            })
            .collect();
    let mut observed = BTreeMap::<(usize, usize), BTreeMap<&str, BTreeSet<&str>>>::new();
    for part in frame.explorer.iter().flatten() {
        for import in part.imports.iter().flatten() {
            if import.resolution != "local"
                || import.evidence_class != "FACT"
                || import.inferred_receiver
            {
                continue;
            }
            if let (Some(&source), Some(&target)) = (
                index.get(&module_key(part.part.as_deref(), &import.source_module)),
                index.get(&module_key(part.part.as_deref(), &import.target_module)),
            ) {
                observed
                    .entry((source, target))
                    .or_default()
                    .entry(import.id.as_str())
                    .or_default()
                    .extend(import.evidence_ids.iter().map(String::as_str));
            }
        }
    }
    for ((source, target), facts) in observed {
        let source_name = topology.modules[source].key();
        let target_name = topology.modules[target].key();
        cells.push(Cell {
            source,
            target,
            owners: (
                tree.place.get(&source_name).copied(),
                tree.place.get(&target_name).copied(),
            ),
            count: facts.len(),
            findings: Vec::new(),
            static_import: true,
            evidence: facts
                .values()
                .flatten()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            facts: facts
                .into_iter()
                .map(|(id, evidence)| {
                    let locations: Vec<_> = evidence
                        .iter()
                        .filter_map(|id| {
                            let location = frame.locations.get(*id)?;
                            Some(json!({"id": id, "path": location.path, "line": location.line}))
                        })
                        .collect();
                    json!({"id": id, "evidence_ids": evidence, "locations": locations})
                })
                .collect(),
            facts_incomplete: false,
            locations: Vec::new(),
        });
    }
    cells
}

fn modules(
    topology: &Topology,
    tree: &Tree,
    cells: &[Cell],
    refs: &mut Refs,
) -> (Vec<Value>, Vec<Value>) {
    let mut fan: Vec<(BTreeSet<usize>, BTreeSet<usize>)> =
        vec![Default::default(); topology.modules.len()];
    for cell in cells {
        fan[cell.source].1.insert(cell.target);
        fan[cell.target].0.insert(cell.source);
    }
    let owned = refs.id("A component of the contract owns the module.");
    let unowned = refs.id("No component of the contract owns the module.");
    let mut rows = Vec::new();
    let mut assignments = Vec::new();
    for (i, module) in topology.modules.iter().enumerate() {
        let key = module.key();
        // The language of the collector that read the module; else the language of its part.
        let language = Some(module.language.clone())
            .filter(|l| !l.is_empty())
            .or_else(|| {
                let owner = *tree.owner.get(&key)?;
                let languages = &tree.languages[owner];
                (!languages.is_empty())
                    .then(|| languages.iter().cloned().collect::<Vec<_>>().join(" + "))
            });
        let mut row = json!({
            // The Explorer restores `name` (the id), `rank`, `evidence_ids`, `symbol_coverage` and
            // `symbols`, which are the same for each module (report-scene.js, the page budget).
            "id": key, "path": module.path, "language": language,
            "fan_in": fan[i].0.len(), "fan_out": fan[i].1.len(),
        });
        // #1617: a module whose identity holds escapes names its real characters; the id stays.
        let shown = archkeel_facts::identity::readable(&module.name);
        if shown != key {
            row["name"] = json!(shown);
        }
        if let Some(part) = &module.part {
            row["part"] = json!(part);
            row["fact_id"] = json!(module.fact_id);
            row["evidence_id"] = json!(module.evidence_id);
        }
        rows.push(row);
        let owner = tree.owner.get(&key).map(|n| refs.id(&tree.nodes[*n].id));
        let candidates: Vec<usize> = owner.into_iter().collect();
        let place = tree.place.get(&key).map(|n| refs.id(&tree.nodes[*n].id));
        let (status, reason) = if owner.is_some() {
            (Shown::Pass, owned)
        } else {
            (Shown::Unknown, unowned)
        };
        assignments.push(json!([i, owner, candidates, status, reason, place]));
    }
    (rows, assignments)
}

type Pairs = BTreeMap<(usize, usize), usize>;
type ObservedPairs = BTreeMap<(usize, usize, bool), usize>;

/// The observed and the declared pairs between the children of one level.
fn pairs(
    level: Option<usize>,
    tree: &Tree,
    cells: &[Cell],
    declared: &[(usize, usize, usize)],
) -> (ObservedPairs, Pairs) {
    let mut observed = ObservedPairs::new();
    for cell in cells {
        let (Some(so), Some(to)) = cell.owners else {
            continue;
        };
        let ends = (tree.child_under(level, so), tree.child_under(level, to));
        if let (Some(s), Some(t)) = ends {
            if s != t {
                *observed.entry((s, t, cell.static_import)).or_default() += cell.count;
            }
        }
    }
    let mut permitted = Pairs::new();
    for (source, target, imports) in declared {
        let ends = (
            tree.child_under(level, *source),
            tree.child_under(level, *target),
        );
        if let (Some(s), Some(t)) = ends {
            if s != t {
                *permitted.entry((s, t)).or_default() += imports;
            }
        }
    }
    (observed, permitted)
}

/// The rows of all levels: the system and each node that has children or modules.
pub(super) fn levels(
    frame: &Frame,
    topology: &Topology,
    tree: &Tree,
    found: &[Finding],
    refs: &mut Refs,
) -> Levels {
    let cells = cells(frame, topology, tree, found);
    let (modules, assignments) = modules(topology, tree, &cells, refs);
    let ids: BTreeMap<&str, usize> = tree
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let declared: Vec<(usize, usize, usize)> = topology
        .requires
        .iter()
        .filter_map(|r| {
            Some((
                *ids.get(r.source.as_str())?,
                *ids.get(r.target.as_str())?,
                r.imports,
            ))
        })
        .collect();
    // The crossings between the parts of a system: an edge with no import site, named by its title.
    let crossings: Vec<(usize, usize, &super::frame::Interface)> = frame
        .interfaces
        .iter()
        .filter_map(|i| {
            Some((
                *ids.get(format!("PART:{}", i.source).as_str())?,
                *ids.get(format!("PART:{}", i.target).as_str())?,
                i,
            ))
        })
        .collect();
    let mut out = Levels {
        modules,
        assignments,
        cells: Vec::new(),
        rows: Vec::new(),
        deviations: Vec::new(),
        balance: Value::Null,
        requires: BTreeMap::new(),
        used_by: BTreeMap::new(),
    };
    let complete = if topology.complete {
        Shown::Pass
    } else {
        Shown::Unknown
    };
    let reason = if topology.complete {
        "The scan names each import between the modules."
    } else {
        "The scan has gaps: some imports may be missing."
    };
    let opened: BTreeSet<usize> = tree
        .nodes
        .iter()
        .filter_map(|n| n.parent)
        .chain(tree.place.values().copied())
        .collect();
    let inputs = Inputs {
        tree,
        cells: &cells,
        declared: &declared,
        crossings: &crossings,
        topology,
        frame,
    };
    let parents = std::iter::once(None).chain(opened.into_iter().map(Some));
    for level in parents {
        let row = level_row(level, &inputs, found, &mut out);
        out.rows.push(json!({
            "parent_id": level.map(|l| &tree.nodes[l].id), "import_status": complete,
            "import_reason": reason, "questions": [], "balance": row.balance,
            "component_ids": row.children, "edges": row.edges, "modules": row.modules,
            "cells": row.cells, "finding_ids": row.findings, "deviation_ids": row.deviations,
        }));
        if level.is_none() {
            out.balance = row.balance;
        }
    }
    out.cells = cells
        .iter()
        .map(|c| {
            json!([
                c.source,
                c.target,
                c.count,
                null,
                c.evidence.iter().map(|id| refs.id(id)).collect::<Vec<_>>(),
                c.findings,
                [],
                c.static_import,
                c.facts,
                c.facts_incomplete,
                c.locations
            ])
        })
        .collect();
    out
}

struct Row {
    children: Vec<String>,
    edges: Vec<Value>,
    modules: Vec<usize>,
    cells: Vec<usize>,
    findings: Vec<usize>,
    deviations: Vec<String>,
    balance: Value,
}

/// What each level reads: the tree, the observed cells, the declared requirements and the crossings.
struct Inputs<'a> {
    tree: &'a Tree,
    cells: &'a [Cell],
    declared: &'a [(usize, usize, usize)],
    crossings: &'a [(usize, usize, &'a super::frame::Interface)],
    topology: &'a Topology,
    frame: &'a Frame,
}

fn level_row(
    level: Option<usize>,
    inputs: &Inputs<'_>,
    found: &[Finding],
    out: &mut Levels,
) -> Row {
    let Inputs {
        tree,
        cells,
        declared,
        crossings,
        topology,
        frame,
    } = *inputs;
    let (observed, permitted) = pairs(level, tree, cells, declared);
    let id = |n: usize| tree.nodes[n].id.clone();
    let level_id = level.map(id);
    let mut deviations = Vec::new();
    let mut deviation = |kind: &str, (s, t): (usize, usize), out: &mut Levels| {
        let name = format!("deviation-{}", out.deviations.len());
        out.deviations.push(json!({"id": name, "kind": kind, "level_id": level_id, "source_id": id(s), "target_id": id(t)}));
        deviations.push(name);
    };
    for (s, t) in observed
        .keys()
        .filter(|(_, _, static_import)| !static_import)
        .map(|(s, t, _)| (*s, *t))
        .collect::<BTreeSet<_>>()
    {
        if !permitted.contains_key(&(s, t)) {
            deviation("undeclared", (s, t), out);
        }
    }
    let unused: Vec<(usize, usize)> = permitted
        .iter()
        .filter(|(p, count)| **count == 0 && !observed.contains_key(&(p.0, p.1, false)))
        .map(|(p, _)| *p)
        .collect();
    for pair in &unused {
        deviation("allowed_unused", *pair, out);
    }
    for ((s, t), imports) in &permitted {
        out.requires.entry(*s).or_default().push((*t, *imports));
    }
    for ((s, t, static_import), sites) in &observed {
        out.used_by
            .entry(*t)
            .or_default()
            .push((*s, *sites, *static_import));
    }
    let inside =
        |owner: Option<usize>| owner.is_some_and(|o| tree.inside(level, o)) || level.is_none();
    let used = permitted
        .keys()
        .filter(|p| observed.contains_key(&(p.0, p.1, false)))
        .count();
    Row {
        children: (0..tree.nodes.len()).filter(|n| tree.nodes[*n].parent == level).map(id).collect(),
        edges: observed
            .iter()
            .map(|((s, t, static_import), sites)| json!({"source_id": id(*s), "target_id": id(*t), "import_sites": sites, "static_import": static_import}))
            .chain(component_edges::project(level, tree, topology, frame))
            .chain(crossings.iter().filter_map(|(s, t, i)| {
                let ends = (tree.child_under(level, *s)?, tree.child_under(level, *t)?);
                (ends.0 != ends.1).then(|| json!({
                    "source_id": id(ends.0), "target_id": id(ends.1), "import_sites": 0,
                    "interface_id": i.id, "crossing": i.title, "schema": i.schema,
                }))
            }))
            .collect(),
        modules: (0..out.modules.len())
            .filter(|m| inside(out.modules[*m]["id"].as_str().and_then(|n| tree.place.get(n).copied())))
            .collect(),
        cells: (0..cells.len()).filter(|c| inside(cells[*c].owners.0) && inside(cells[*c].owners.1)).collect(),
        findings: (0..found.len())
            .filter(|f| found[*f].modules.iter().any(|m| inside(tree.place.get(m).copied())))
            .collect(),
        deviations,
        balance: json!({"declared": permitted.len(), "used": used,
            "undeclared": observed.keys().filter(|(_,_,static_import)| !static_import).map(|(s,t,_)| (*s,*t)).collect::<BTreeSet<_>>().iter().filter(|p| !permitted.contains_key(p)).count(),
            "allowed_unused": unused.len()}),
    }
}
