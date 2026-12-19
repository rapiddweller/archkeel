// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn grant_obligation_pass_fail_and_incomplete_coverage_unknown() {
    let reqs = json!([{
        "component": "provider",
        "rationale": "Must call ping.",
        "through": ["api.ping"],
        "obligation": "required"
    }]);

    // PASS: observed crossing exists.
    let pass = eval_python_requires(reqs.clone(), |reply| {
        add_import(
            reply,
            "IMP-1",
            "EVD-IMP-1",
            "app/consumer/__init__.py",
            "app.consumer",
            "app.provider",
            "app",
            Target::Local {
                import_id: FactId::new("IMP-1"),
                module: ModuleName::new("app.provider"),
                file: "app/provider/__init__.py".to_owned(),
                runtime_file: None,
                declaration_file: None,
            },
        );
        let imports = reply
            .facts
            .sections
            .iter_mut()
            .find_map(|s| match s {
                Section::Imports(list) => Some(list),
                _ => None,
            })
            .expect("imports section");
        if let Some(archkeel_facts::sections::ImportFact::Import(d)) =
            imports.last_mut().map(|r| &mut r.data)
        {
            d.symbol = Some("ping".to_owned());
            d.symbols_known = true;
            d.reexport_chain = Some(vec!["app.provider.ping".to_owned()]);
        }
    });
    assert_eq!(verdict(&pass, "REQ"), ("PASS".to_owned(), None));

    // FAIL: zero observed usage and consumer coverage is complete.
    let fail = eval_python_requires(reqs.clone(), |_| {});
    assert_eq!(verdict(&fail, "REQ").0, "FAIL");
    let req = fail.iter().find(|r| r.rule() == "REQ").unwrap();
    assert!(matches!(
        req.violations(),
        [crate::Violation::Unrequired {
            cause: crate::RequiresCause::UnusedRequiredGrant,
            cited,
            symbol: None,
            ..
        }] if cited.possible() && cited.evidence().is_empty()
            && cited.source_module() == "consumer" && cited.target_module() == "provider"
    ));

    // UNKNOWN: zero observed usage and consumer has a coverage gap.
    let unknown = eval_python_requires(reqs, |reply| {
        add_whole_scope_gap(reply, "EVD-gap", "app/consumer/__init__.py", "app.consumer");
    });
    assert_eq!(verdict(&unknown, "REQ").0, "UNKNOWN");
    let missing = unknown.iter().find(|r| r.rule() == "REQ").unwrap();
    assert!(missing
        .result()
        .holds()
        .iter()
        .any(|reason| reason.to_string().contains("consumer -> provider")));
}
