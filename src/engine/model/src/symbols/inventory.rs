// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the symbol inventories and check their coverage (AD-512, AD-747).

use std::collections::HashMap;

use archkeel_contract::{EntityKind, ResolutionKind};

use super::{Edge, Entity, Symbols};
use crate::symbol_inventory::Inventory;

/// The collector's base evidence for one class.
#[derive(Debug)]
pub(crate) struct BaseReceipt {
    pub(crate) resolved: bool,
    pub(crate) stable_owner: bool,
}

impl BaseReceipt {
    fn merge(&mut self, other: &Self) {
        self.resolved &= other.resolved;
        self.stable_owner &= other.stable_owner;
    }
}

impl Symbols {
    /// The observed entities in reply order.
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    /// The observed sites in reply order.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// True when the class has base coverage and its recorded bases and nested bases resolve.
    /// A caller with its own written inventory can supply the coverage proof.
    pub fn bases_complete(&self, class: &str, written_coverage: bool) -> bool {
        let Some(receipt) = self.bases.get(class) else {
            return false;
        };
        // A producer can omit base edges when it has neither a stable owner nor a closed inventory.
        receipt.resolved
            && (written_coverage
                || receipt.stable_owner
                || self
                    .check_member_inventory(class, &[EntityKind::Method])
                    .is_ok())
            && self.bases.iter().all(|(id, receipt)| {
                receipt.resolved
                    || id == class
                    || !self.ancestors(id).iter().any(|item| item == class)
            })
    }

    /// Check that exactly one complete inventory covers each kind and that its members belong to the owner.
    pub fn check_member_inventory(&self, owner: &str, kinds: &[EntityKind]) -> Result<(), String> {
        let Some(inventories) = self.inventories.get(owner) else {
            return Err("the collector states no member inventory of the owner".to_owned());
        };
        for kind in kinds {
            let mut found = inventories
                .iter()
                .filter(|inventory| inventory.kinds.contains(kind));
            let inventory = match (found.next(), found.next()) {
                (Some(inventory), None) => inventory,
                (None, _) => {
                    return Err(format!("no member inventory holds a {}", kind.word()));
                }
                (Some(_), Some(_)) => {
                    return Err("the owner has more than one member inventory of a kind".to_owned());
                }
            };
            if !inventory.complete {
                let reason = inventory.reason.as_deref().unwrap_or("no reason stated");
                return Err(format!("the member inventory is partial: {reason}"));
            }
            let held = inventory.members.iter().all(|id| {
                self.get(id)
                    .is_some_and(|member| member.parent.as_deref() == Some(owner))
            });
            if !held {
                return Err("a member of the inventory is no entity of the owner".to_owned());
            }
        }
        Ok(())
    }

    /// The classes without a stated list of their attributes or of their methods.
    pub fn unlisted_classes(&self) -> impl Iterator<Item = &str> {
        let rows = self.inventories.iter();
        let stated = |found: &[Inventory], kind| {
            let mut rows = found.iter().filter(|row| row.kinds.contains(&kind));
            rows.any(|row| row.listed.is_some())
        };
        let both = [EntityKind::Attribute, EntityKind::Method];
        rows.filter(move |(_, found)| !both.into_iter().all(|kind| stated(found, kind)))
            .map(|(class, _)| class.as_str())
    }

    /// Merge part symbol tables while rebinding cross-part `ref:<name>` edges to defined entities.
    pub(crate) fn join(parts: Vec<Self>) -> Self {
        if parts.len() <= 1 {
            return parts.into_iter().next().unwrap_or_default();
        }
        let mut joined = Self::default();
        let mut deferred_refs = Vec::new();
        let mut raw_edges = Vec::new();
        for part in parts {
            if joined.broken.is_none() {
                joined.broken = part.broken;
            }
            for (class_id, receipt) in part.bases {
                joined
                    .bases
                    .entry(class_id)
                    .and_modify(|current| current.merge(&receipt))
                    .or_insert(receipt);
            }
            for (owner, items) in part.inventories {
                joined.inventories.entry(owner).or_default().extend(items);
            }
            joined.unread_names.extend(part.unread_names);
            raw_edges.extend(part.edges);
            let resolvable: Vec<bool> = part
                .entities
                .iter()
                .enumerate()
                .map(|(idx, entity)| {
                    part.lookup
                        .get(&entity.name)
                        .is_some_and(|indices| indices.contains(&idx))
                })
                .collect();
            for (entity, can_resolve) in part.entities.into_iter().zip(resolvable) {
                partition_part_entity(&mut joined, &mut deferred_refs, entity, can_resolve);
            }
        }
        let remapped = rebind_cross_part_refs(&mut joined, deferred_refs);
        for mut edge in raw_edges {
            remap_edge(&mut edge, &remapped);
            joined.edges.push(edge);
        }
        joined
    }
}

fn partition_part_entity(
    joined: &mut Symbols,
    deferred_refs: &mut Vec<(Entity, bool)>,
    entity: Entity,
    can_resolve: bool,
) {
    if !entity.defined && entity.id.starts_with("ref:") {
        deferred_refs.push((entity, can_resolve));
    } else if joined.by_id.contains_key(&entity.id) {
        joined.refuse(&format!("duplicate symbol id across parts: {}", entity.id));
    } else {
        joined.insert(entity, can_resolve);
    }
}

fn rebind_cross_part_refs(
    joined: &mut Symbols,
    deferred_refs: Vec<(Entity, bool)>,
) -> HashMap<String, Option<String>> {
    let mut defined_by_name: HashMap<String, Vec<String>> = HashMap::new();
    for (name, indices) in &joined.lookup {
        for &index in indices {
            let entity = &joined.entities[index];
            // A member that only the type checker lists has an owner, but no definition.
            // Iterating `lookup` excludes non-resolvable entities such as `refscope:`.
            if entity.defined || entity.parent.is_some() {
                defined_by_name
                    .entry(name.clone())
                    .or_default()
                    .push(entity.id.clone());
            }
        }
    }
    let mut remapped = HashMap::new();
    for (entity, can_resolve) in deferred_refs {
        match defined_by_name.get(&entity.name).map(Vec::as_slice) {
            Some([single]) => {
                remapped.insert(entity.id, Some(single.clone()));
            }
            Some([]) | None => {
                if !joined.by_id.contains_key(&entity.id) {
                    joined.insert(entity, can_resolve);
                }
            }
            Some(_) => {
                remapped.insert(entity.id, None);
            }
        }
    }
    remapped
}

fn remap_edge(edge: &mut Edge, remapped: &HashMap<String, Option<String>>) {
    if let Some(Some(new_source)) = remapped.get(&edge.source) {
        edge.source = new_source.clone();
    }
    if let Some(target) = &edge.target {
        match remapped.get(target) {
            Some(Some(new_target)) => edge.target = Some(new_target.clone()),
            Some(None) => {
                edge.target = None;
                edge.resolution = ResolutionKind::Partial;
            }
            None => {}
        }
    }
    for candidate in &mut edge.candidates {
        match remapped.get(candidate) {
            Some(Some(found)) => candidate.clone_from(found),
            Some(None) => {
                edge.exhaustive = false;
                edge.resolution = ResolutionKind::Partial;
            }
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/uml_inventory_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/uml_symbols_tests.rs"]
mod base_tests;
