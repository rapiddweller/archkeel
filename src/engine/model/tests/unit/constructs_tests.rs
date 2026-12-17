// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn inventory_exhaustion_keeps_the_construct_already_read() -> Result<(), Box<dyn std::error::Error>>
{
    let mut facts = crate::edges::tests::golden().ok_or("golden reply")?.facts;
    let first: Record<ConstructFact> = serde_json::from_value(serde_json::json!({
        "id": "CONSTRUCT-first", "evidence_class": "FACT", "area": "constructs",
        "kind": "assert_statement", "title": "assert", "subjects": [],
        "evidence_ids": [], "fact_ids": [],
        "data": {"owner": "shop", "construct": "assert"}
    }))?;
    let mut second = first.clone();
    second.id = archkeel_facts::ids::FactId::new("CONSTRUCT-second");
    facts.capabilities.constructs.clear();
    facts.sections = vec![Section::Constructs(vec![first, second])];
    let mut inventory = Constructs::default();
    assert_eq!(
        inventory.collect(&facts, Work(2)),
        Err(Reason::TooManyRows("construct work"))
    );
    assert_eq!(inventory.sites.len(), 1);
    assert_eq!(inventory.sites[0].id, "CONSTRUCT-first");
    Ok(())
}
