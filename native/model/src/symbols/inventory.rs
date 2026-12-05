// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the symbol inventories and check their coverage (AD-512, AD-747).

use archkeel_contract::EntityKind;

use super::{Edge, Entity, Symbols};

impl Symbols {
    /// The observed entities in reply order.
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    /// The observed sites in reply order.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// True when the base inventory covers the class and every class inside it.
    pub fn bases_complete(&self, class: &str) -> bool {
        self.bases.get(class) == Some(&true)
            && self.bases.iter().all(|(id, resolved)| {
                *resolved || id == class || !self.ancestors(id).iter().any(|item| item == class)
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
                    let word = serde_json::to_value(kind).unwrap_or_default();
                    let word = word.as_str().unwrap_or_default();
                    return Err(format!("no member inventory holds a {word}"));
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
}

#[cfg(test)]
#[path = "../uml_inventory_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../uml_symbols_tests.rs"]
mod base_tests;
