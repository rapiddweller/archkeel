// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The public module-level items of a reply (AD-670): each symbol at module level that the
//! collector states as declared public. The graph reads them when a rule needs them; the rule
//! (`published.rs`) judges them.

use archkeel_contract::PublicItemKind;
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
fn fields(fact: &SymbolFact) -> (&str, &str, bool, &str, &str) {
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
    let top = parent.is_none()
        && (visibility.basis == "macro_call"
            || qualified_name
                .strip_prefix(module.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                == Some(name.as_str()));
    (
        module.as_str(),
        name,
        top,
        &visibility.kind,
        &visibility.basis,
    )
}

/// The module and name of each module-level symbol of the reply, whatever its visibility
/// (AD-1048): a `target_symbol` that is declared in no module is a typo.
pub(crate) fn declared(facts: &Facts) -> std::collections::HashSet<(String, String)> {
    facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(records) => Some(records),
            _ => None,
        })
        .flatten()
        .filter_map(|record| {
            let (module, name, top, _, _) = fields(record.payload());
            top.then(|| (module.to_owned(), name.to_owned()))
        })
        .collect()
}

fn item(record: &Record<SymbolFact>, linked: bool) -> Option<PublicItem> {
    let symbol = record.payload();
    let kind = kind_of(symbol)?;
    let (module, name, top, visibility, basis) = fields(symbol);
    let named = basis != "macro_call";
    (top && visibility == "public").then(|| PublicItem {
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
mod tests {
    use archkeel_facts::data::{CallableData, ClassData, Declared};
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
    use archkeel_facts::nested::VisibilityDetail;
    use archkeel_facts::vocab::{Area, ClassKind, EvidenceClass};
    use archkeel_facts::{Record, SymbolFact};

    use super::item;

    fn record(
        id: &str,
        module: &str,
        name: &str,
        qualified_name: &str,
        basis: &str,
        class: bool,
    ) -> Record<SymbolFact> {
        let header = Declared {
            module: ModuleName::new(module),
            package: PackageName::new("native"),
            name: name.to_owned(),
            qualified_name: qualified_name.to_owned(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: VisibilityDetail {
                basis: basis.to_owned(),
                kind: "public".to_owned(),
                spelling: "pub".to_owned(),
            },
        };
        Record {
            id: FactId::new(id),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{qualified_name} declaration"),
            subjects: vec![qualified_name.to_owned()],
            evidence_ids: vec![EvidenceId::new("EVD-1")],
            fact_ids: Vec::new(),
            data: if class {
                SymbolFact::Class(ClassData::declared(header, ClassKind::Protocol))
            } else {
                SymbolFact::Function(CallableData::declared(header, None))
            },
        }
    }

    #[test]
    fn saved_symbols_cannot_supply_a_live_console_user() {
        let mut function = record("SYM-1", "app", "main", "app.main", "declared", false);
        let proof = super::EntryEvidence {
            path: "pyproject.toml".into(),
            key: Some("project.scripts.tool".into()),
        };
        function
            .callable_mut()
            .unwrap()
            .console_scripts
            .push(proof.clone());
        assert_eq!(item(&function, true).unwrap().console_scripts, [proof]);
        assert!(item(&function, false).unwrap().console_scripts.is_empty());
    }

    #[test]
    fn inline_private_mod_items_are_not_module_level_while_top_level_and_macro_calls_stay() {
        let inline_fn = record(
            "SYM-1",
            "native.provider",
            "helper_inline",
            "native.provider.internal_inline.helper_inline",
            "declared",
            false,
        );
        assert!(item(&inline_fn, true).is_none());

        let sealed_trait = record(
            "SYM-2",
            "native.store",
            "Sealed",
            "native.store.sealed.Sealed",
            "declared",
            true,
        );
        assert!(item(&sealed_trait, true).is_none());

        let top_fn = record(
            "SYM-3",
            "native.provider",
            "secret_op",
            "native.provider.secret_op",
            "declared",
            false,
        );
        let found = item(&top_fn, true).expect("top-level pub fn");
        assert_eq!(
            (found.module.as_str(), found.name.as_str(), found.named),
            ("native.provider", "secret_op", true)
        );

        let macro_item = record(
            "SYM-4",
            "native.provider",
            "$n",
            "native.provider.inner.$n",
            "macro_call",
            false,
        );
        let found_macro = item(&macro_item, true).expect("unread macro_call item stays");
        assert!(!found_macro.named);
    }
}
