// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{DeclaredSignature, DeclaredType, EntityKind};

use super::{relate, SignatureRelation};
use crate::symbols::{Entity, Signature, Symbols};

fn declared(binding: Option<&str>) -> DeclaredSignature {
    DeclaredSignature {
        component: "c".to_owned(),
        operation: "api.run".to_owned(),
        binding: binding.map(str::to_owned),
        parameters: Vec::new(),
        returns: DeclaredType::Name("unit".to_owned()),
        is_async: false,
    }
}

fn entity(id: &str, name: &str, complete: bool, defined: bool) -> Entity {
    let mut entity = Entity::named(id.to_owned(), EntityKind::Function, name, Vec::new());
    entity.defined = defined;
    entity.signature = complete.then(|| Signature {
        parameters: Vec::new(),
        returns: None,
    });
    entity
}

fn table(entities: Vec<Entity>) -> Symbols {
    let mut symbols = Symbols::default();
    for item in entities {
        symbols.push(item);
    }
    symbols
}

fn kind(binding: Option<&str>, symbols: Option<&Symbols>) -> String {
    let list = [declared(binding)];
    let related = relate(&list, symbols);
    match &related[0].relation {
        SignatureRelation::BindingMissing => "binding-missing",
        SignatureRelation::NoSymbolTable => "no-table",
        SignatureRelation::NoObserved => "no-observed",
        SignatureRelation::Ambiguous(_) => "ambiguous",
        SignatureRelation::ObservedIncomplete(_) => "incomplete",
        SignatureRelation::Matched(_) => "matched",
    }
    .to_owned()
}

#[test]
fn each_state_of_a_binding_has_its_own_relation() {
    let symbols = table(vec![
        entity("a", "app.run", true, true),
        entity("b", "app.partial", false, true),
        entity("c", "app.twice", true, true),
        entity("d", "app.twice", true, true),
        entity("e", "app.referenced", true, false),
    ]);
    let cases = [
        (None, "binding-missing"),
        (Some("app:run"), "matched"),
        (Some("app:partial"), "incomplete"),
        (Some("app:twice"), "ambiguous"),
        (Some("app:absent"), "no-observed"),
        // A name that a site only refers to is not an observed definition.
        (Some("app:referenced"), "no-observed"),
    ];
    for (binding, expected) in cases {
        assert_eq!(kind(binding, Some(&symbols)), expected, "{binding:?}");
    }
}

#[test]
fn a_matched_relation_holds_the_observed_entity_and_its_signature() {
    let symbols = table(vec![entity("a", "app.Service.run", true, true)]);
    let list = [declared(Some("app:Service.run"))];
    let related = relate(&list, Some(&symbols));
    assert!(
        matches!(related[0].relation, SignatureRelation::Matched(_)),
        "{:?}",
        related[0].relation
    );
    let SignatureRelation::Matched(found) = &related[0].relation else {
        return;
    };
    assert_eq!((found.id.as_str(), found.signature.is_some()), ("a", true));
    assert_eq!(related[0].declared.operation, "api.run");
}

#[test]
fn a_missing_or_refused_table_relates_nothing() {
    assert_eq!(kind(Some("app:run"), None), "no-table");
    let mut refused = table(vec![entity("a", "app.run", true, true)]);
    refused.refuse("a record that the reference engine refuses");
    assert_eq!(kind(Some("app:run"), Some(&refused)), "no-table");
    // A binding is missing before a table is: the declaration is the first fact.
    assert_eq!(kind(None, None), "binding-missing");
}

#[test]
fn the_pairs_keep_the_order_of_the_declaration() {
    let symbols = table(vec![entity("a", "app.run", true, true)]);
    let list = [
        declared(Some("app:run")),
        declared(None),
        declared(Some("app:x")),
    ];
    let order: Vec<_> = relate(&list, Some(&symbols))
        .iter()
        .map(|pair| pair.declared.binding.clone())
        .collect();
    assert_eq!(
        order,
        [Some("app:run".to_owned()), None, Some("app:x".to_owned())]
    );
}
