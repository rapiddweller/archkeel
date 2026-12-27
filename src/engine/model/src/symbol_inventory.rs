// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The member inventories of a class as the model reads them (AD-747): the entity kinds of each
//! inventory, whether the collector states it complete, why not, and the ids of its members.

use std::collections::HashMap;

use archkeel_contract::EntityKind;
use archkeel_facts::data::ClassData;
use archkeel_facts::envelope::FileFact;
use archkeel_facts::nested::MemberInventory;
use archkeel_facts::vocab::{InventoryStatus, MemberKind};
use archkeel_facts::{Record, SymbolFact};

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
    /// A type checker listed the members of this kind. An empty list is also a list.
    pub(crate) listed: bool,
}

impl Inventory {
    pub(crate) fn all(data: &ClassData) -> Vec<Self> {
        let rows = data.member_inventories.iter();
        rows.map(|record| Self {
            listed: data.unrecorded_attributes.is_some(),
            ..Self::of(record)
        })
        .collect()
    }

    pub(crate) fn of(record: &MemberInventory) -> Self {
        let kinds: &'static [EntityKind] = match record.kind {
            MemberKind::Attribute => &[EntityKind::Attribute, EntityKind::EnumLiteral],
            MemberKind::Method => &[EntityKind::Method],
        };
        Inventory {
            listed: false,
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

/// The members of each class without a record, by the id of the class. They are no definitions, but
/// rules can name them.
pub(crate) fn unrecorded<'a>(
    files: &'a [FileFact],
    records: &'a [Record<SymbolFact>],
) -> Vec<(&'a str, EntityKind, &'a str)> {
    let mut methods: HashMap<String, Vec<&str>> = HashMap::new();
    for file in files {
        for (class, name) in file
            .unrecorded_functions
            .iter()
            .filter_map(|name| name.rsplit_once('.'))
        {
            let class = format!("{}.{class}", file.module.as_str());
            methods.entry(class).or_default().push(name);
        }
    }
    let mut found = Vec::new();
    for record in records {
        let SymbolFact::Class(data) = record.payload() else {
            continue;
        };
        // Without a type report, nobody asks for these members.
        let Some(attributes) = &data.unrecorded_attributes else {
            continue;
        };
        let id = record.fact_id().as_str();
        let methods = methods.get(&data.qualified_name).into_iter().flatten();
        // The report knows which function is a property.
        let methods = methods.filter(|name| !attributes.iter().any(|row| row == *name));
        found.extend(
            attributes
                .iter()
                .map(|name| (id, EntityKind::Attribute, name.as_str())),
        );
        found.extend(methods.map(|name| (id, EntityKind::Method, *name)));
    }
    found
}
