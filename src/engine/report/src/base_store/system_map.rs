// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Group published relations into system map edges.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use archkeel_store::{
    BaseTables, ElementRow, RelationKind, RelationResolution, RelationRow, SystemMapEdgeRow,
};

use super::location_index::compact_json;
use super::metrics::readable;

struct Contributor<'a> {
    rel: &'a RelationRow,
    source: String,
    target: Option<String>,
    projected: bool,
    priority: u8,
}

pub(crate) fn populate_system_map_edges(tables: &mut BaseTables) -> Result<(), String> {
    let elem_kinds: BTreeMap<&str, &str> = tables
        .element
        .iter()
        .map(|e| (e.id.as_str(), e.kind.as_str()))
        .collect();
    let visible = select_system_visible(&tables.element);
    let owners_by_id = compute_map_owners(&tables.element, &visible);

    let mut contributors: Vec<Contributor<'_>> = Vec::new();
    for rel in &tables.relation {
        let src_owners = owners_by_id.get(rel.source.as_str());
        let tgt_owners = rel.target.as_deref().and_then(|t| owners_by_id.get(t));
        if src_owners.is_none() && tgt_owners.is_none() {
            continue;
        }
        if rel.kind == RelationKind::ImportSite && rel.resolution != Some(RelationResolution::Local)
        {
            continue;
        }
        let priority = u8::from(
            rel.kind == RelationKind::Import
                && elem_kinds.get(rel.source.as_str()) == Some(&"component"),
        );

        let src_list: Vec<&str> = src_owners
            .map(|s| s.iter().copied().collect())
            .unwrap_or_else(|| vec![rel.source.as_str()]);
        let tgt_list: Vec<Option<&str>> = match (rel.target.as_deref(), tgt_owners) {
            (None, _) => vec![None],
            (Some(_), Some(ts)) => ts.iter().map(|t| Some(*t)).collect(),
            (Some(t), None) => vec![Some(t)],
        };

        for eff_src in &src_list {
            for eff_tgt in &tgt_list {
                let projected =
                    *eff_src != rel.source.as_str() || *eff_tgt != rel.target.as_deref();
                contributors.push(Contributor {
                    rel,
                    source: (*eff_src).to_owned(),
                    target: eff_tgt.map(str::to_owned),
                    projected,
                    priority,
                });
            }
        }
    }

    type GroupKey = (String, Option<String>, RelationKind, RelationResolution);
    let mut groups: BTreeMap<GroupKey, Vec<Contributor<'_>>> = BTreeMap::new();
    for item in contributors {
        let resolution = item.rel.resolution.unwrap_or(RelationResolution::Unknown);
        groups
            .entry((
                item.source.clone(),
                item.target.clone(),
                item.rel.kind,
                resolution,
            ))
            .or_default()
            .push(item);
    }

    let mut pairs: Vec<(String, SystemMapPair)> = Vec::with_capacity(groups.len());
    for ((source, target, kind, resolution), items) in groups {
        pairs.push(build_pair_row(source, target, kind, resolution, &items)?);
    }

    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    tables.system_map_edge = pairs
        .into_iter()
        .enumerate()
        .map(|(seq, (_, pair))| pair.into_row(i64::try_from(seq).unwrap_or(i64::MAX)))
        .collect();
    Ok(())
}

struct SystemMapPair {
    source: String,
    target: Option<String>,
    kind: RelationKind,
    resolution: RelationResolution,
    count: i64,
    aggregate: bool,
    relation_id: String,
    aggregate_id: String,
    origin: Option<String>,
    source_name: Option<String>,
    target_name: Option<String>,
}

impl SystemMapPair {
    fn into_row(self, seq: i64) -> SystemMapEdgeRow {
        SystemMapEdgeRow {
            seq,
            source: self.source,
            target: self.target,
            kind: self.kind,
            resolution: self.resolution,
            count: self.count,
            aggregate: self.aggregate,
            relation_id: self.relation_id,
            aggregate_id: self.aggregate_id,
            origin: self.origin,
            source_name: self.source_name,
            target_name: self.target_name,
        }
    }
}

fn build_pair_row(
    source: String,
    target: Option<String>,
    kind: RelationKind,
    resolution: RelationResolution,
    items: &[Contributor<'_>],
) -> Result<(String, SystemMapPair), String> {
    let p0_ev = items
        .iter()
        .filter(|i| i.priority == 0)
        .map(|i| i.rel)
        .min_by(|a, b| a.id.cmp(&b.id));
    let p1_ev = items
        .iter()
        .filter(|i| i.priority == 1)
        .map(|i| i.rel)
        .min_by(|a, b| a.id.cmp(&b.id));
    let evidence = p0_ev
        .or(p1_ev)
        .ok_or_else(|| "system_map_edge group unexpectedly empty".to_owned())?;

    let aggregate = items.len() > 1
        || items.iter().any(|i| {
            i.projected
                || matches!(
                    i.rel.kind,
                    RelationKind::SourceCall | RelationKind::ImportSite
                )
        });

    let sum_p0: i64 = items
        .iter()
        .filter(|i| i.priority == 0)
        .map(|i| i.rel.count.unwrap_or(1))
        .sum();
    let has_p0 = items.iter().any(|i| i.priority == 0);
    let count = if has_p0 {
        sum_p0
    } else {
        items
            .iter()
            .filter(|i| i.priority == 1)
            .map(|i| i.rel.count.unwrap_or(1))
            .sum()
    };

    let origin = Some(edge_origin(kind).to_owned());
    if aggregate {
        let aggregate_id = compact_json(&(
            "system",
            "components",
            "",
            &source,
            &target,
            kind.as_str(),
            resolution.as_str(),
            false,
        ))?;
        let sort_key = evidence.id.clone();
        Ok((
            sort_key,
            SystemMapPair {
                source,
                target,
                kind,
                resolution,
                count,
                aggregate: true,
                relation_id: evidence.id.clone(),
                aggregate_id,
                origin,
                source_name: None,
                target_name: evidence.target_name.as_deref().map(readable),
            },
        ))
    } else {
        let sort_key = items[0].rel.id.clone();
        Ok((
            sort_key,
            SystemMapPair {
                source,
                target,
                kind,
                resolution,
                count,
                aggregate: false,
                relation_id: evidence.id.clone(),
                aggregate_id: String::new(),
                origin,
                source_name: evidence.source_name.as_deref().map(readable),
                target_name: evidence.target_name.as_deref().map(readable),
            },
        ))
    }
}

fn edge_origin(kind: RelationKind) -> &'static str {
    match kind {
        RelationKind::Requires | RelationKind::Interface => "declared",
        RelationKind::Call
        | RelationKind::SourceCall
        | RelationKind::Import
        | RelationKind::ImportSite
        | RelationKind::InferredReceiver => "observed_static",
    }
}

fn select_system_visible(elements: &[ElementRow]) -> Vec<String> {
    let has_parts = elements
        .iter()
        .any(|e| e.parent == "system" && e.kind == "part");
    let has_components = elements
        .iter()
        .any(|e| e.parent == "system" && e.kind == "component");

    let mut visible: Vec<String> = elements
        .iter()
        .filter(|e| {
            e.parent == "system"
                && if has_parts {
                    matches!(e.kind.as_str(), "part" | "component")
                } else if has_components {
                    e.kind == "component"
                } else {
                    e.kind == "module"
                }
        })
        .map(|e| e.id.clone())
        .collect();
    visible.sort();
    visible
}

fn compute_map_owners<'a>(
    elements: &'a [ElementRow],
    visible: &'a [String],
) -> BTreeMap<&'a str, BTreeSet<&'a str>> {
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut mods: Vec<(&str, &str, &str, &str)> = Vec::new();
    for e in elements {
        children
            .entry(e.parent.as_str())
            .or_default()
            .push(e.id.as_str());
        if e.kind == "module" {
            mods.push((
                e.id.as_str(),
                e.name.as_str(),
                e.path.as_deref().unwrap_or(""),
                e.parent.as_str(),
            ));
        }
    }

    let mut twins: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for &(sid, sname, spath, _) in &mods {
        for &(tid, tname, tpath, tparent) in &mods {
            if tparent == "system" && tid != sid && tname == sname && tpath == spath {
                twins.entry(sid).or_default().push(tid);
            }
        }
    }

    let seed_ids: BTreeSet<&str> = visible.iter().map(String::as_str).collect();
    let mut visited: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut queue: VecDeque<(&str, &str)> = VecDeque::new();
    for v in &seed_ids {
        visited.insert((*v, *v));
        queue.push_back((*v, *v));
    }

    while let Some((vis, cur)) = queue.pop_front() {
        let next = children
            .get(cur)
            .into_iter()
            .flatten()
            .chain(twins.get(cur).into_iter().flatten());
        for &target_id in next {
            if !seed_ids.contains(target_id) && visited.insert((vis, target_id)) {
                queue.push_back((vis, target_id));
            }
        }
    }

    let mut by_id: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (vis, id) in visited {
        by_id.entry(id).or_default().insert(vis);
    }
    if let Some(sys) = elements.iter().find(|e| e.id == "system") {
        by_id.entry(sys.id.as_str()).or_default().insert("system");
    }
    by_id
}
