// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The public module-level items of a reply (AD-670): each symbol at module level that the
//! collector states as declared public. The graph reads them when a rule needs them; the rule
//! (`published.rs`) judges them.

use std::collections::HashMap;

use archkeel_contract::{PublicItemKind, VisibilityKind};
use archkeel_facts::data::entry_points::EntryEvidence;
use archkeel_facts::envelope::Facts;
use archkeel_facts::{Record, Section, SymbolFact};

/// One public module-level item of the reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicItem {
    /// The original symbol fact.
    pub fact_id: String,
    /// The module that defines it.
    pub module: String,
    /// Its name.
    pub name: String,
    /// Its kind, as the symbol facts name it.
    pub kind: PublicItemKind,
    /// The evidence of its definition.
    pub evidence: Vec<String>,
    /// False when the collector does not read the name: a macro call gives it (AD-718).
    pub named: bool,
    /// Manifest keys bound to this function by the linked collector.
    pub console_scripts: Vec<EntryEvidence>,
}

/// The kind of a symbol record; a method is a member, not an item.
fn kind_of(fact: &SymbolFact) -> Option<PublicItemKind> {
    Some(match fact {
        SymbolFact::Class(_) => PublicItemKind::Class,
        SymbolFact::Function(_) => PublicItemKind::Function,
        SymbolFact::Method(_) => return None,
        SymbolFact::Constant(_) => PublicItemKind::Constant,
        SymbolFact::TypeAlias(_) => PublicItemKind::TypeAlias,
        SymbolFact::Binding(_) => PublicItemKind::Binding,
        SymbolFact::Alias(_) => PublicItemKind::Alias,
        SymbolFact::DynamicBinding(_) => PublicItemKind::DynamicBinding,
        SymbolFact::StaticConstant(_) => PublicItemKind::StaticConstant,
        SymbolFact::Macro(_) => PublicItemKind::Macro,
        // A module-level variable is a binding of its module.
        SymbolFact::Attribute(_) => PublicItemKind::Binding,
    })
}

/// The public module-level items of the symbol facts, in reply order.
pub(crate) fn items(facts: &Facts, linked: bool) -> Vec<PublicItem> {
    let records: &[Record<SymbolFact>] = facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(records) => Some(records.as_slice()),
            _ => None,
        })
        .unwrap_or(&[]);
    records
        .iter()
        .filter_map(|record| item(record, linked))
        .collect()
}

/// The module, name, parent and visibility of a symbol record, whatever its kind: the parent is
/// reduced to whether the symbol is at module level (not inside an inline module or type).
fn fields(fact: &SymbolFact) -> (&str, &str, bool, VisibilityKind, bool) {
    let (module, name, qualified_name, parent, visibility) = match fact {
        SymbolFact::Class(d) => (
            &d.module,
            &d.name,
            &d.qualified_name,
            &d.parent,
            &d.visibility_detail,
        ),
        SymbolFact::Function(d) | SymbolFact::Method(d) => (
            &d.module,
            &d.name,
            &d.qualified_name,
            &d.parent,
            &d.visibility_detail,
        ),
        SymbolFact::Constant(d)
        | SymbolFact::TypeAlias(d)
        | SymbolFact::Binding(d)
        | SymbolFact::Alias(d)
        | SymbolFact::DynamicBinding(d)
        | SymbolFact::StaticConstant(d)
        | SymbolFact::Macro(d)
        | SymbolFact::Attribute(d) => (
            &d.module,
            &d.name,
            &d.qualified_name,
            &d.parent,
            &d.visibility_detail,
        ),
    };
    let named = visibility.name_read();
    let top = parent.is_none()
        && (!named
            || qualified_name
                .strip_prefix(module.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                == Some(name.as_str()));
    (
        module.as_str(),
        name,
        top,
        crate::symbols::parse(&visibility.kind).unwrap_or(VisibilityKind::Unknown),
        named,
    )
}

/// The module and name of each module-level symbol of the reply, whatever its visibility
/// (AD-1048): a `target_symbol` that is declared in no module is a typo.
pub(crate) fn declared(facts: &Facts) -> HashMap<String, HashMap<String, VisibilityKind>> {
    let mut names = HashMap::new();
    for record in facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(records) => Some(records),
            _ => None,
        })
        .flatten()
    {
        let (module, name, top, visibility, named) = fields(record.payload());
        if !top {
            continue;
        }
        let visibility = if named {
            visibility
        } else {
            VisibilityKind::Unknown
        };
        names
            .entry(module.to_owned())
            .or_insert_with(HashMap::new)
            .entry(name.to_owned())
            .and_modify(|previous| {
                if *previous != visibility {
                    *previous = VisibilityKind::Unknown;
                }
            })
            .or_insert(visibility);
    }
    names
}

fn item(record: &Record<SymbolFact>, linked: bool) -> Option<PublicItem> {
    let symbol = record.payload();
    let kind = kind_of(symbol)?;
    let (module, name, top, visibility, named) = fields(symbol);
    (top && visibility == VisibilityKind::Public).then(|| PublicItem {
        fact_id: record.fact_id().as_str().to_owned(),
        named,
        module: module.to_owned(),
        name: name.to_owned(),
        kind,
        console_scripts: match symbol {
            SymbolFact::Function(data) if linked => data.console_scripts.clone(),
            _ => Vec::new(),
        },
        evidence: record
            .evidence_ids
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
    })
}

#[cfg(test)]
#[path = "../tests/unit/published_items_tests.rs"]
mod tests;
