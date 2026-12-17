// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: a registry model must preserve every written helper path and every unproved identity.

use crate::collect::tests::run;
use crate::reply::Collected;

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde = \"1.0\"\nschemars = \"=1.2.3\"\n";
const LOCK: &str = include_str!("../../../../../../../tests/rust_known_derives.lock");

fn facts(manifest: &str, source: &str, lock: &str) -> Collected {
    run(
        &[
            ("crates/Cargo.toml", manifest),
            ("crates/Cargo.lock", lock),
            ("crates/src/lib.rs", "mod a; mod b;"),
            ("crates/src/a.rs", source),
            ("crates/src/b.rs", "pub mod helper {}"),
        ],
        false,
    )
}

fn derive_gaps(facts: &Collected) -> Vec<&str> {
    facts
        .gaps
        .iter()
        .filter(|g| g.title.contains("derive macro"))
        .map(|g| g.title.as_str())
        .collect()
}

#[test]
fn helper_proof_belongs_to_one_inventory_and_never_clears_a_member_hold() {
    use archkeel_facts::vocab::{InventoryStatus, MemberKind};
    use archkeel_facts::SymbolFact;

    let source = r#"
        #[derive(serde::Serialize)] #[serde(deny_unknown_fields)] #[derive(Debug)]
        pub struct S { pub x: u8 }
        #[derive(serde::Serialize)] #[serde(rename_all = "snake_case")] pub enum E { A, B }
        mod nested { #[other] pub struct S { pub x: u8 } }
        #[derive(serde::Serialize)] #[serde(deny_unknown_fields)]
        pub struct Gated { #[cfg(unix)] pub x: u8 }
        #[derive(serde::Serialize)] #[serde(rename_all = "snake_case")]
        pub enum Conditional { #[cfg(unix)] A, B }
        #[derive(serde::Serialize)] #[serde(transparent)] pub struct Tuple(u8);
        #[serde(deny_unknown_fields)] #[derive(serde::Serialize)] pub struct Before;
        mod shadow {
            use mac::derive;
            #[derive(serde::Serialize)] #[serde(deny_unknown_fields)] pub struct S;
        }
    "#;
    for (lock, expected) in [(LOCK, 2), ("", 0)] {
        let found = facts(MANIFEST, source, lock);
        let mut complete = Vec::new();
        let mut count = 0;
        for symbol in &found.symbols {
            let SymbolFact::Class(class) = symbol.payload() else {
                continue;
            };
            let inventory = class
                .member_inventories
                .iter()
                .find(|i| i.kind == MemberKind::Attribute)
                .unwrap();
            count += 1;
            if inventory.status == InventoryStatus::Complete {
                complete.push(class.qualified_name.as_str());
            }
        }
        assert_eq!(count, 8);
        complete.sort_unstable();
        assert_eq!(complete, &["ns.app.a.E", "ns.app.a.S"][..expected]);
    }
}

#[test]
fn proven_registry_derives_keep_helper_paths_as_edges_without_an_expansion_gap() {
    for source in [
        "use serde::Serialize; #[derive(Serialize)] struct S { #[serde(with = \"crate::b::helper\")] x: u8 }",
        "use serde::Serialize; #[derive(Serialize)] struct S { #[serde(with = \"crate::r#b::helper\")] x: u8 }",
        "use serde::Deserialize as De; #[derive(De)] struct S { #[serde(default)] x: u8 }",
        "#[derive(schemars::JsonSchema)] struct S { #[schemars(with = \"crate::b::T\")] x: u8 }",
        "#[derive(serde::Serialize, schemars::JsonSchema)] struct S { #[schemars(extend(\"const\" = \"value\"))] x: u8 }",
    ] {
        let found = facts(MANIFEST, source, LOCK);
        assert!(derive_gaps(&found).is_empty(), "{:?}", derive_gaps(&found));
        if source.contains("crate::b") || source.contains("crate::r#b") {
            assert!(found.imports.iter().any(|r| r.payload().data().source_module.as_str() == "ns.app.a"
                && r.payload().data().target_module.as_str() == "ns.app.b"));
        }
    }
}

#[test]
fn unproved_sources_globs_patches_and_helper_values_keep_the_gap() {
    for (manifest, source, lock) in [
        (
            MANIFEST.to_owned(),
            "use serde::*; #[derive(Serialize)] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.replace("serde = \"1.0\"", "serde = { path = \"../serde\" }"),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.replace(
                "serde = \"1.0\"",
                "renamed = { package = \"serde\", path = \"../serde\" }",
            ),
            "#[derive(renamed::Serialize)] struct S;",
            LOCK.to_owned(),
        ),
        (
            format!("{MANIFEST}\n[patch.crates-io]\nserde_derive = {{ path = \"../mac\" }}"),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] #[serde(unknown_key)] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(schemars::JsonSchema)] struct S { #[schemars(extend(\"const\" = crate::b::value()))] x: u8 }",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] struct S { #[serde(with = \"not a path\")] x: u8 }",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] struct S;",
            String::new(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.replace("version = 4", "version = 9"),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.replace("name = \"serde_derive\"", "name = \"unverified_derive\""),
        ),
        (
            MANIFEST.replace("version = \"0.0.0\"", "version = \"0.0.1\""),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.replace("serde = \"1.0\"", "serde = \"2\""),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] #[cfg_attr(unix, serde(with = \"helper\"))] struct S;",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] struct S { #[serde(bound = \"T: Trait<{m!()}>\")] x: u8 }",
            LOCK.to_owned(),
        ),
        (
            MANIFEST.to_owned(),
            "#[derive(serde::Serialize)] struct S;",
            LOCK.replace(
                "registry+https://github.com/rust-lang/crates.io-index",
                "git+https://example.invalid/serde",
            ),
        ),
    ] {
        let found = facts(&manifest, source, &lock);
        assert!(!derive_gaps(&found).is_empty(), "{manifest}\n{source}");
    }
}

#[test]
fn a_bare_helper_module_is_an_edge_not_an_unplaced_name() {
    let found = run(&[
        ("crates/Cargo.toml", MANIFEST), ("crates/Cargo.lock", LOCK),
        ("crates/src/lib.rs", "mod a;"),
        ("crates/src/a.rs", "mod codec; #[derive(serde::Serialize)] struct S { #[serde(with = \"codec\")] x: u8 }"),
        ("crates/src/a/codec.rs", ""),
    ], false);
    assert!(derive_gaps(&found).is_empty());
    assert!(found
        .imports
        .iter()
        .any(|r| r.payload().data().source_module.as_str() == "ns.app.a"
            && r.payload().data().target_module.as_str() == "ns.app.a.codec"));
}

#[test]
fn deeply_nested_helper_type_strings_keep_a_gap_without_reaching_the_parser() {
    let ty = format!("{}u8{}", "Vec<".repeat(2000), ">".repeat(2000));
    let source =
        format!("#[derive(schemars::JsonSchema)] struct S {{ #[schemars(with = {ty:?})] x: u8 }}");
    assert!(!derive_gaps(&facts(MANIFEST, &source, LOCK)).is_empty());
}

#[test]
fn a_registry_dependency_can_be_renamed_but_a_workspace_macro_is_not_registry_code() {
    let found = facts(
        &MANIFEST.replace(
            "serde = \"1.0\"",
            "renamed = { package = \"serde\", version = \"1.0\" }",
        ),
        "#[derive(renamed::Serialize)] struct S;",
        LOCK,
    );
    assert!(derive_gaps(&found).is_empty());
    let found = run(&[
        ("crates/Cargo.toml", "[workspace]\nmembers=[\"app\", \"mac\"]"),
        ("crates/Cargo.lock", LOCK),
        ("crates/app/Cargo.toml", "[package]\nname=\"app\"\nversion=\"0.0.0\"\nedition=\"2021\"\n[dependencies]\nserde={path=\"../mac\"}"),
        ("crates/app/src/lib.rs", "#[derive(serde::Serialize)] struct S;"),
        ("crates/mac/Cargo.toml", "[package]\nname=\"serde\"\nversion=\"1.0.230\"\nedition=\"2021\"\n[lib]\nproc-macro=true"),
        ("crates/mac/src/lib.rs", "extern crate proc_macro; #[proc_macro_derive(Serialize)] pub fn derive(_:proc_macro::TokenStream)->proc_macro::TokenStream { \"fn hidden() {}\".parse().unwrap() }"),
    ], false);
    assert!(!derive_gaps(&found).is_empty());
}

#[test]
fn enum_variant_globs_and_block_local_globs_cannot_shadow_module_derives() {
    for source in [
        "enum E { V } use E::*; #[derive(Clone, Debug)] struct S;",
        "#[derive(Clone, Debug)] struct S; fn f() { use external::*; }",
        "mod safe { pub struct T; } use safe::*; #[derive(Clone, Debug)] struct S;",
    ] {
        let found = facts(MANIFEST, source, LOCK);
        assert!(
            derive_gaps(&found).is_empty(),
            "{source}: {:?}",
            derive_gaps(&found)
        );
    }
}

#[test]
fn external_and_macro_reexporting_globs_still_withhold_builtin_identity() {
    for source in [
        "use external::*; #[derive(Clone)] struct S;",
        "mod mac { pub use external::Clone; } use mac::*; #[derive(Clone)] struct S;",
    ] {
        assert!(
            !derive_gaps(&facts(MANIFEST, source, LOCK)).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn standard_crate_aliases_and_a_missing_prelude_do_not_prove_builtin_derives() {
    let manifest = format!("{MANIFEST}std = {{ path = \"../custom\" }}\n");
    assert!(!derive_gaps(&facts(
        &manifest,
        "#[derive(std::clone::Clone)] struct S;",
        LOCK
    ))
    .is_empty());
    assert!(!derive_gaps(&facts(
        MANIFEST,
        "#![no_implicit_prelude] #[derive(Clone)] struct S;",
        LOCK
    ))
    .is_empty());
}

#[test]
fn source_configs_anywhere_below_scan_roots_withhold_registry_models() {
    let mut missed = Vec::new();
    for config in [
        "crates/.cargo/config",
        "crates/app/.cargo/config.toml",
        "crates/not-a-crate/deep/.cargo/config.toml",
        ".cargo/config.toml",
    ] {
        let found = run(
            &[
                ("crates/Cargo.toml", "[workspace]\nmembers=[\"app\"]"),
                ("crates/Cargo.lock", LOCK),
                ("crates/app/Cargo.toml", MANIFEST),
                (
                    "crates/app/src/lib.rs",
                    "#[derive(serde::Serialize)] struct S;",
                ),
                (
                    config,
                    "[source.crates-io]\nreplace-with = \"v\"\n[source.v]\ndirectory = \"vendor\"",
                ),
            ],
            false,
        );
        if derive_gaps(&found).is_empty() {
            missed.push(config);
        }
    }
    assert!(missed.is_empty(), "{missed:?}");
    assert!(derive_gaps(&facts(
        MANIFEST,
        "#[derive(serde::Serialize)] struct S;",
        LOCK
    ))
    .is_empty());
}

#[test]
fn registry_override_and_inheritance_plants_keep_their_proof_boundaries() {
    for suffix in [
        "[patch.crates-io]\nserde = { path = \"../vendor\" }",
        "[replace]\n\"serde:1.0.230\" = { path = \"../vendor\" }",
    ] {
        assert!(
            !derive_gaps(&facts(
                &format!("{MANIFEST}\n{suffix}"),
                "#[derive(serde::Serialize)] struct S;",
                LOCK
            ))
            .is_empty(),
            "{suffix}"
        );
    }
    let missing = run(
        &[
            ("crates/Cargo.toml", MANIFEST),
            ("crates/src/lib.rs", "#[derive(serde::Serialize)] struct S;"),
        ],
        false,
    );
    assert!(!derive_gaps(&missing).is_empty());
    for inherited in ["\"1.0\"", "{ path = \"../vendor\", version = \"1.0\" }"] {
        let workspace = format!(
            "[workspace]\nmembers=[\"app\"]\n[workspace.dependencies]\nserde = {inherited}"
        );
        let member = MANIFEST.replace("serde = \"1.0\"", "serde = { workspace = true }");
        let found = run(
            &[
                ("crates/Cargo.toml", &workspace),
                ("crates/Cargo.lock", LOCK),
                ("crates/app/Cargo.toml", &member),
                (
                    "crates/app/src/lib.rs",
                    "#[derive(serde::Serialize)] struct S;",
                ),
            ],
            false,
        );
        assert_eq!(derive_gaps(&found).is_empty(), inherited == "\"1.0\"");
    }
}

#[test]
fn a_shadowed_derive_attribute_does_not_prove_registered_helpers() {
    let found = facts(
        MANIFEST,
        "use mac::derive; #[derive(serde::Serialize)] struct S { #[serde(default)] x: u8 }",
        LOCK,
    );
    assert!(found
        .gaps
        .iter()
        .any(|g| g.title.contains("attribute macro derive")));
    assert!(found
        .gaps
        .iter()
        .any(|g| g.title.contains("attribute macro serde")));
}

#[test]
fn shadowed_schemars_and_a_foreign_attribute_keep_expansion_gaps() {
    let shadowed = facts(
        MANIFEST,
        "mod schemars { pub use mac::JsonSchema; } #[derive(schemars::JsonSchema)] struct S;",
        LOCK,
    );
    assert!(!derive_gaps(&shadowed).is_empty());
    let foreign = facts(
        MANIFEST,
        "#[mac::schemars] #[derive(schemars::JsonSchema)] struct S { #[schemars(extend(\"const\" = \"value\"))] x: u8 }",
        LOCK,
    );
    assert!(foreign
        .gaps
        .iter()
        .any(|gap| gap.title.contains("attribute macro mac::schemars")));
}

#[test]
fn a_config_search_past_the_depth_bound_withholds_the_model() {
    let path = format!("crates/{}file", "d/".repeat(130));
    let tree = archkeel_source::test_tree::Tree::new(&[(&path, "")]);
    let mut source_tree = archkeel_source::SourceTree::new(&tree.path());
    assert!(crate::registry_overrides::configs(&mut source_tree)
        .all
        .is_some());
}

#[cfg(unix)]
#[test]
fn a_config_symlink_withholds_the_model_without_following_it() {
    let tree = archkeel_source::test_tree::Tree::new(&[("crates/file", "")]);
    std::os::unix::fs::symlink("/does-not-exist", tree.root.join("crates/.cargo")).unwrap();
    let mut source_tree = archkeel_source::SourceTree::new(&tree.path());
    assert!(crate::registry_overrides::configs(&mut source_tree)
        .all
        .is_some());
    assert!(source_tree.problems.is_empty());
}

#[test]
fn lint_only_cfg_attr_and_schemars_not_default_keep_proven_derive_identity() {
    for source in [
        "use serde::Serialize;\n#[derive(Serialize)]\n#[serde(rename_all = \"snake_case\")]\nenum E {\n    A,\n    #[cfg_attr(not(test), expect(dead_code, reason = \"kept\"))]\n    #[serde(rename = \"b\")]\n    B,\n}",
        "use schemars::JsonSchema;\nuse serde::{Deserialize, Serialize};\n#[derive(Serialize, Deserialize, JsonSchema)]\nstruct S {\n    #[serde(default)]\n    #[schemars(!default)]\n    x: u8,\n}",
    ] {
        let found = facts(MANIFEST, source, LOCK);
        assert!(found.gaps.is_empty(), "{source}: {:?}", found.gaps);
    }
    // Counter-examples: non-lint cfg_attr, schemars !unknown, serde !default, and macro in cfg_attr keep gaps.
    for source in [
        "#[derive(serde::Serialize)]\nenum E { #[cfg_attr(unix, expect(dead_code), serde(skip))] A }",
        "#[derive(serde::Serialize)]\nenum E { #[cfg_attr(unix, must_use = crate::b::msg!())] A }",
        "#[derive(schemars::JsonSchema)]\nstruct S { #[schemars(!unknown_key)] x: u8 }",
        "#[derive(serde::Serialize)]\nstruct S { #[serde(!default)] x: u8 }",
        "#[derive(schemars::JsonSchema)]\nstruct S { #[schemars(!with = \"crate::b::T\")] x: u8 }",
    ] {
        let found = facts(MANIFEST, source, LOCK);
        assert!(!found.gaps.is_empty(), "expected gap for {source}");
    }
}

#[test]
fn schema_extensions_require_literal_data_and_a_locked_macro() {
    let source = r#"#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[schemars(extend("if" = serde_json::json!({"properties":{"ops":{"maxItems":0}}}),
                           "then" = serde_json::json!({"required":["uses"]})))]
        struct Interface { #[serde(default)] ops: u8 }"#;
    let manifest = format!("{MANIFEST}serde_json = \"1.0\"\n");
    let lock = LOCK.replace(
        "[\"serde\", \"schemars\"]",
        "[\"serde\", \"schemars\", \"serde_json\"]",
    ) + r#"
[[package]]
name = "serde_json"
version = "1.0.157"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc"
"#;
    let found = facts(&manifest, source, &lock);
    assert!(found.gaps.is_empty(), "{:?}", found.gaps);
    for changed in [
        source.replace(":0", ":crate::b::value()"),
        source.replace(":0", ":other!()"),
        format!("mod serde_json {{ pub use mac::json; }} {source}"),
    ] {
        assert!(
            !derive_gaps(&facts(&manifest, &changed, &lock)).is_empty(),
            "{changed}"
        );
    }
    assert!(!derive_gaps(&facts(
        &manifest,
        source,
        &lock.replace("1.0.157", "1.0.156")
    ))
    .is_empty());
}
