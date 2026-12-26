// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The member inventories of a class as the model reads them (AD-747): the entity kinds of each
//! inventory, whether the collector states it complete, why not, and the ids of its members.

use archkeel_contract::EntityKind;
use archkeel_facts::data::ClassData;
use archkeel_facts::nested::MemberInventory;
use archkeel_facts::vocab::{InventoryStatus, MemberKind};
use archkeel_facts::{Record, SymbolFact};

use crate::symbols::{evidence, Entity};

/// One member inventory of a class.
#[derive(Clone, Debug)]
pub(crate) struct Inventory {
    /// The entity kinds of its members: an enum literal is an attribute declaration of its enum.
    pub(crate) kinds: &'static [EntityKind],
    pub(crate) complete: bool,
    /// Why the collector does not state it complete.
    pub(crate) reason: Option<String>,
    /// The ids of the members.
    pub(crate) members: Vec<String>,
}

impl Inventory {
    pub(crate) fn of(record: &MemberInventory) -> Self {
        let kinds: &'static [EntityKind] = match record.kind {
            MemberKind::Attribute => &[EntityKind::Attribute, EntityKind::EnumLiteral],
            MemberKind::Method => &[EntityKind::Method],
        };
        Inventory {
            kinds,
            complete: record.status == InventoryStatus::Complete,
            reason: record.reason.clone(),
            members: record
                .definition_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
        }
    }
}

/// The members that only the type checker lists. They are no definitions, but rules can name them.
pub(crate) fn unrecorded(
    record: &Record<SymbolFact>,
    data: &ClassData,
    owner: &Entity,
) -> Vec<Entity> {
    [
        (EntityKind::Attribute, &data.unrecorded_attributes),
        (EntityKind::Method, &data.unrecorded_methods),
    ]
    .into_iter()
    .flat_map(|(kind, names)| names.iter().flatten().map(move |name| (kind, name)))
    .map(|(kind, short)| {
        let name = format!("{}.{short}", owner.name);
        let id = format!("member:{}:{short}", owner.id);
        let mut member = Entity::named(id, kind, &name, evidence(&record.evidence_ids));
        member.defined = false;
        member.parent = Some(owner.id.clone());
        member
    })
    .collect()
}
