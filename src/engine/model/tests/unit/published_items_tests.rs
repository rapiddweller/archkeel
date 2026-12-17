// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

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
