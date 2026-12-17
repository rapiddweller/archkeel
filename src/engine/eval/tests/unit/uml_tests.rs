// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use serde_json::json;

#[test]
fn a_uml_target_reads_exclusions_only_in_its_own_scope() -> Result<(), String> {
    let subject = "shop.src.data.local_x2e_ts";
    let contract = crate::tests::contract(|raw| {
        raw[0].1["rules"] = json!([]);
        raw[0].1["declarations"] = json!({"uml": {
            "schema_version": "1.1.0", "relationships": [], "scopes": [],
            "entities": [{"id": "module", "kind": "module", "qualified_name": subject,
                "language": "typescript", "presence": "planned", "provenance": ["target.md"],
                "responsibilities": ["Own these declarations."], "parent_id": "data",
                "file_path": "src/data/local.ts"}]
        }});
    })
    .ok_or("UML contract refused")?;
    let target = contract
        .declarations()
        .as_ref()
        .and_then(|d| d.uml().as_ref())
        .ok_or("UML target missing")?;
    let changed_code = |module| GapEffect::Modules {
        modules: vec![archkeel_facts::ids::ModuleName::new(module)],
    };
    assert_eq!(
        reads_effect(target, &changed_code(subject)),
        Some(Doubt::Code(subject.to_owned()))
    );
    assert_eq!(
        reads_effect(target, &changed_code("shop.src.other_x2e_ts")),
        None
    );
    assert_eq!(
        reads_effect(
            target,
            &GapEffect::Symbols {
                modules: vec![archkeel_facts::ids::ModuleName::new(subject)],
            }
        ),
        None
    );
    let hold = Reason::from(archkeel_model::Cause::Receipt("a test source was excluded"));
    for (excluded, affected) in [
        (Some("shop.src.other_test_x2e_ts"), false),
        (Some(subject), true),
        (None, true),
    ] {
        let archived = crate::tests::reply_or_refusal(|_| {})?;
        let mut observed = archived.reply().clone();
        observed
            .facts
            .excluded_sources
            .push(archkeel_facts::envelope::ExcludedSource {
                path: "src/other.test.ts".to_owned(),
                module: excluded.map(archkeel_facts::ids::ModuleName::new),
            });
        let reply = archkeel_admission::ingest_typed(observed)?;
        let model = crate::tests::derive_model(&contract, &reply, crate::tests::shop_settings())
            .map_err(|why| why.to_string())?;
        assert_eq!(reads_excluded(&model, target), affected);
        assert!(!reads_imports(target, subject));
        let scope = crate::proof::Scope::of(&model);
        let (outcome, holds, windows) = compare(&model, target, affected.then_some(&hold), &scope);
        assert_eq!(holds.contains(&hold), affected);
        assert!(windows.is_empty());
        assert_eq!(matches!(outcome, UmlOutcome::Pass), !affected);
    }
    Ok(())
}
