// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::typescript::Prepared;
use super::*;

#[test]
fn a_typescript_code_index_wins_over_the_other_modes() {
    use archkeel_typescript_collector::Mode;

    for (index, exports, automatic, expected) in [
        (true, true, true, Mode::CodeIndex),
        (false, true, true, Mode::Exports),
        (false, false, true, Mode::Discovery),
        (false, false, false, Mode::Verification),
    ] {
        let scope = archkeel_source::ReadScope::Whole;
        let prepared = Prepared {
            scope,
            exports,
            automatic,
        };
        assert_eq!(prepared.mode(index), expected);
    }
}

#[test]
fn a_linked_reply_cannot_select_another_profiles_checks() {
    for &expected in Profile::ALL {
        for &actual in Profile::ALL {
            assert_eq!(ensure_profile(expected, actual).is_ok(), expected == actual);
        }
    }
}

#[test]
fn test_sources_follow_the_registered_collector() {
    let python = registered(Profile::Python).tests.unwrap();
    let typescript = registered(Profile::TypeScript).tests.unwrap();
    assert!(python.contains("src/test_order.py"));
    assert!(!typescript.contains("src/test_order.py"));
    assert!(typescript.contains("src/order.spec.ts"));
    assert!(!python.contains("src/order.spec.ts"));
    assert!(registered(Profile::Java).tests.is_none());
}

#[test]
fn an_http_client_cannot_claim_a_process_launch() {
    use crate::tests::{identity, scan};

    let dir = source_project(
        "python",
        "shop/start.py",
        "from subprocess import run\ndef start():\n    return run(['/opt/worker'])\n",
    );
    let result = scan(&identity(dir.to_str().unwrap()), 1 << 20).unwrap();
    let mut facts = result.reply.facts().clone();
    assert_eq!(facts.process_launches.len(), 1);
    assert!(facts.http_get_routes.is_empty());
    check_at(&facts, None).unwrap();
    facts.profile = Profile::TypeScript;
    assert!(matches!(
        check_at(&facts, None),
        Err(ClaimFailure::UnregisteredConnector)
    ));
}

fn source_project(language: &str, file: &str, source: &str) -> crate::repository::tests::Scratch {
    use std::fs;

    let dir = crate::repository::tests::scratch("bind-syntax");
    let path = dir.join("src").join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
    fs::write(dir.join(".archkeel.json"), "{}").unwrap();
    fs::write(
        dir.join("archkeel.toml"),
        format!("[scan]\nlanguage='{language}'\nroots=['src']\nnamespace='shop'\n"),
    )
    .unwrap();
    crate::tests::commit(&dir);
    dir
}

#[test]
fn an_unresolved_import_keeps_the_written_name_and_its_site() {
    use crate::tests::{identity, scan};
    use archkeel_facts::{envelope::Target, ImportFact};

    let dir = source_project(
        "java",
        "Order.java",
        "import remote.Catalog;\nclass Order {}",
    );
    let result = scan(&identity(dir.to_str().unwrap()), 1 << 20).unwrap();
    let facts = result.reply.facts();
    let records = facts
        .sections
        .iter()
        .find_map(ImportFact::records)
        .expect("missing imports section");
    assert_eq!(records.len(), 1);
    assert!(matches!(facts.imports.as_slice(),
        [Target::Unresolved { import_id, specifier, .. }]
        if import_id == records[0].fact_id() && specifier == "remote.Catalog"
    ));
    assert_eq!(facts.coverage.gaps.len(), 1);
    assert_eq!(records[0].evidence_ids.len(), 1);
    assert_eq!(records[0].evidence_ids, facts.coverage.gaps[0].evidence_ids);
}

#[test]
fn direct_import_coverage_needs_both_sections_a_live_reply_and_unchanged_sources() {
    use crate::tests::{identity, scan};
    use archkeel_facts::{profile_traits::Layout, Section};
    use std::fs;

    let dir = source_project("java", "Order.java", "class Order {}");
    let result = scan(&identity(dir.to_str().unwrap()), 1 << 20).unwrap();
    let facts = result.reply.facts();
    assert_eq!(facts.analysis_capabilities().layout, Layout::DirectImports);
    let mut missing = facts.clone();
    missing
        .sections
        .retain(|s| !matches!(s, Section::Imports(_)));
    assert_eq!(missing.analysis_capabilities().layout, Layout::Other);
    let mut missing = facts.clone();
    missing
        .sections
        .retain(|s| !matches!(s, Section::Unknowns(_)));
    assert_eq!(missing.analysis_capabilities().layout, Layout::Other);
    let mut archive = facts.clone();
    archive.profile_limits = None;
    assert_eq!(archive.analysis_capabilities().layout, Layout::Other);
    fs::write(dir.join("src/Order.java"), "class Changed {}").unwrap();
    let error = bind(
        result.profile,
        &result.root,
        &archkeel_source::ReadScope::Whole,
        result.reply.reply(),
    )
    .unwrap_err();
    assert!(error
        .reason
        .contains("src/Order.java differs from its digest"));
}

#[test]
fn the_scan_settings_pass_an_empty_namespace_on_and_still_refuse_a_malformed_one() {
    // AD-4469: only the request check in Facts decides which language needs a namespace.
    for (text, accepted) in [
        ("namespace = ''", true),
        ("namespace = 'shop.orders'", true),
        ("namespace = '1shop'", false),
    ] {
        let scan: toml::Table = toml::from_str(text).unwrap();
        for profile in Profile::ALL {
            assert_eq!(
                super::python::import_scope(&scan, *profile).is_ok(),
                accepted,
                "{text} {profile:?}"
            );
        }
    }
}
