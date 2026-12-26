// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Tests and counter-examples for `super::` and cross-module resolution of crate vs local items.

use archkeel_facts::envelope::Target;

use crate::collect::tests::{is_declared, run, APP, BASE, WORKSPACE};
use crate::modules::{index, Outcome};
use crate::resolve::Named;
use crate::source::walk as list_files;
use crate::tree::walk;

fn resolve_path(files: &[(&str, &str)], module: &str, path: &str) -> Outcome {
    let mut all = vec![(
        "Cargo.toml",
        "[package]\nname = \"app\"\nedition = \"2021\"\n",
    )];
    all.extend_from_slice(files);
    let root = archkeel_source::test_tree::Tree::new(&all);
    let mut source = archkeel_source::SourceTree::new(&root.path());
    let listed = list_files(&mut source, "", None).0;
    let root_path = root.path();
    let workspace = crate::test_cargo::discover(&root_path, &mut source, &listed, "ns");
    let walked = walk(&mut source, &workspace, false);
    let found = index(&workspace, &walked.modules);
    let module = walked.modules.iter().find(|m| m.module == module).unwrap();
    let frame = found.frame(&module.module).unwrap();
    let reference = module
        .scan
        .references
        .iter()
        .find(|r| r.path == path)
        .unwrap();
    found.resolve(frame, reference)
}

fn collected_edges(files: &[(&str, &str)], source_module: &str) -> Vec<(String, String, String)> {
    let facts = run(files, false);
    let mut rows: Vec<_> = facts
        .imports
        .iter()
        .filter(|record| !is_declared(record))
        .filter(|record| record.payload().data().source_module.as_str() == source_module)
        .map(|record| {
            let data = record.payload().data();
            let target = facts
                .head
                .imports
                .iter()
                .find(|t| t.import_id().as_str() == record.fact_id().as_str())
                .unwrap();
            let kind = match target {
                Target::Builtin { .. } => "builtin",
                Target::External { .. } => "external",
                Target::Local { .. } => "local",
                Target::Unresolved { .. } => "unresolved",
            };
            (
                kind.to_owned(),
                data.target_module.as_str().to_owned(),
                data.specifier.clone().unwrap_or_default(),
            )
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn parent_private_std_use_resolves_super_and_type_path_to_builtin_not_local_parent() {
    let files = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub struct FactId;\n"),
        ("crates/app/Cargo.toml", APP),
        (
            "crates/app/src/lib.rs",
            "mod discovery;\nuse std::time::Duration;\n",
        ),
        (
            "crates/app/src/discovery.rs",
            "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    let edges = collected_edges(&files, "ns.app.discovery");
    assert_eq!(
        edges,
        [
            (
                "builtin".to_owned(),
                "std".to_owned(),
                "Duration::ZERO".to_owned()
            ),
            (
                "builtin".to_owned(),
                "std".to_owned(),
                "super::Duration".to_owned()
            ),
            // `use super::Duration;` writes the parent module.
            (
                "local".to_owned(),
                "ns.app".to_owned(),
                "super::Duration".to_owned()
            ),
        ],
        "{edges:?}"
    );
    let facts = run(&files, false);
    assert!(facts.gaps.is_empty(), "{:?}", facts.gaps);
}

#[test]
fn parent_private_external_use_resolves_super_and_type_path_to_external_crate() {
    let files = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}\n"),
        ("crates/app/Cargo.toml", APP),
        (
            "crates/app/src/lib.rs",
            "mod discovery;\nuse serde_json::Value;\n",
        ),
        (
            "crates/app/src/discovery.rs",
            "use super::Value;\nfn f() {\n    let _ = Value::Null;\n}\n",
        ),
    ];
    let edges = collected_edges(&files, "ns.app.discovery");
    assert_eq!(
        edges,
        [
            (
                "external".to_owned(),
                "serde_json".to_owned(),
                "Value::Null".to_owned()
            ),
            (
                "external".to_owned(),
                "serde_json".to_owned(),
                "super::Value".to_owned()
            ),
            // `use super::Value;` writes the parent module.
            (
                "local".to_owned(),
                "ns.app".to_owned(),
                "super::Value".to_owned()
            ),
        ],
        "{edges:?}"
    );
    let facts = run(&files, false);
    assert!(facts.gaps.is_empty(), "{:?}", facts.gaps);
}

#[test]
fn parent_module_use_of_std_submodule_resolves_child_use_to_builtin() {
    let files = [
        ("src/lib.rs", "mod child;\nuse std::time;\n"),
        (
            "src/child.rs",
            "use super::time::Duration;\nfn f() {\n    let _ = super::time::Duration::ZERO;\n}\n",
        ),
    ];
    assert_eq!(
        resolve_path(&files, "ns.app.child", "super::time::Duration"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );
    assert_eq!(
        resolve_path(&files, "ns.app.child", "super::time::Duration::ZERO"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );
}

#[test]
fn parent_private_workspace_crate_use_resolves_super_to_workspace_crate() {
    let files = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub struct Shape;\n"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", "mod child;\nuse base::Shape;\n"),
        (
            "crates/app/src/child.rs",
            "use super::Shape;\nfn f() {\n    let _ = Shape::new();\n}\n",
        ),
    ];
    let edges = collected_edges(&files, "ns.app.child");
    assert_eq!(
        edges,
        [
            // `use super::Shape;` writes the parent module.
            (
                "local".to_owned(),
                "ns.app".to_owned(),
                "super::Shape".to_owned()
            ),
            (
                "local".to_owned(),
                "ns.base_crate".to_owned(),
                "Shape::new".to_owned()
            ),
            (
                "local".to_owned(),
                "ns.base_crate".to_owned(),
                "super::Shape".to_owned()
            ),
        ],
        "{edges:?}"
    );
}

#[test]
fn parent_local_definition_and_local_reexport_still_resolve_locally() {
    let local_def = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", ""),
        ("crates/app/Cargo.toml", APP),
        (
            "crates/app/src/lib.rs",
            "mod child;\npub struct Duration;\nimpl Duration { pub const ZERO: Self = Self; }\n",
        ),
        (
            "crates/app/src/child.rs",
            "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    assert_eq!(
        collected_edges(&local_def, "ns.app.child"),
        [
            (
                "local".to_owned(),
                "ns.app".to_owned(),
                "Duration::ZERO".to_owned()
            ),
            (
                "local".to_owned(),
                "ns.app".to_owned(),
                "super::Duration".to_owned()
            ),
        ]
    );

    let local_reexport = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", ""),
        ("crates/app/Cargo.toml", APP),
        (
            "crates/app/src/lib.rs",
            "mod inner;\nmod child;\npub use inner::Duration;\n",
        ),
        (
            "crates/app/src/inner.rs",
            "pub struct Duration;\nimpl Duration { pub const ZERO: Self = Self; }\n",
        ),
        (
            "crates/app/src/child.rs",
            "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    let facts = run(&local_reexport, false);
    let mut chains: Vec<_> = facts
        .imports
        .iter()
        .filter(|r| r.payload().data().source_module.as_str() == "ns.app.child")
        .map(|r| {
            let d = r.payload().data();
            (
                d.target_module.as_str().to_owned(),
                d.specifier.clone().unwrap_or_default(),
                d.reexport_chain.clone().unwrap_or_default(),
            )
        })
        .collect();
    chains.sort();
    assert_eq!(
        chains,
        [
            (
                "ns.app".to_owned(),
                "Duration::ZERO".to_owned(),
                vec![
                    "ns.app.Duration".to_owned(),
                    "ns.app.inner.Duration".to_owned()
                ]
            ),
            (
                "ns.app".to_owned(),
                "super::Duration".to_owned(),
                vec![
                    "ns.app.Duration".to_owned(),
                    "ns.app.inner.Duration".to_owned()
                ]
            ),
        ]
    );
}

#[test]
fn glob_and_multihop_super_respect_external_vs_local_without_infinite_loops() {
    // Multi-hop `super::super::Duration`
    let multihop = [
        ("src/lib.rs", "mod mid;\nuse std::time::Duration;\n"),
        ("src/mid.rs", "mod leaf;\n"),
        (
            "src/mid/leaf.rs",
            "use super::super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    assert_eq!(
        resolve_path(&multihop, "ns.app.mid.leaf", "super::super::Duration"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );
    assert_eq!(
        resolve_path(&multihop, "ns.app.mid.leaf", "Duration::ZERO"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );

    // Chained `super` through intermediate module
    let chained = [
        ("src/lib.rs", "mod mid;\nuse std::time::Duration;\n"),
        ("src/mid.rs", "mod leaf;\nuse super::Duration;\n"),
        (
            "src/mid/leaf.rs",
            "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    assert_eq!(
        resolve_path(&chained, "ns.app.mid.leaf", "super::Duration"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );
    assert_eq!(
        resolve_path(&chained, "ns.app.mid.leaf", "Duration::ZERO"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );

    // Glob `use super::*;` with external item vs local item
    let glob_ext = [
        ("src/lib.rs", "mod child;\nuse std::time::Duration;\n"),
        (
            "src/child.rs",
            "use super::*;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    assert_eq!(
        resolve_path(&glob_ext, "ns.app.child", "Duration::ZERO"),
        Outcome::Crate(Named::Sysroot("std".to_owned()))
    );

    let glob_local = [
        (
            "src/lib.rs",
            "mod inner;\nmod child;\npub use inner::Thing;\n",
        ),
        ("src/inner.rs", "pub struct Thing;\n"),
        (
            "src/child.rs",
            "use super::*;\nfn f() {\n    let _ = Thing::new();\n}\n",
        ),
    ];
    // `pub use inner::Thing;` is an item re-export: the glob names the parent module.
    assert!(matches!(
        resolve_path(&glob_local, "ns.app.child", "Thing::new"),
        Outcome::Edge(edge) if edge.module == "ns.app" && edge.symbol.as_deref() == Some("Thing")
    ));

    // Cyclic use chain terminates with `Unknown` (no infinite loop)
    let cyclic = [
        ("src/lib.rs", "mod a;\nmod b;\n"),
        ("src/a.rs", "pub use crate::b::X;\n"),
        (
            "src/b.rs",
            "pub use crate::a::X;\nfn f() {\n    let _ = super::a::X;\n}\n",
        ),
    ];
    assert!(matches!(
        resolve_path(&cyclic, "ns.app.b", "super::a::X"),
        Outcome::Unknown(_)
    ));
}

#[test]
fn missing_conditional_and_shadowed_super_targets_stay_non_passing() {
    // Missing item in parent: keeps local edge to parent (never false `None` / false PASS)
    let missing = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", ""),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", "mod child;\n"),
        ("crates/app/src/child.rs", "use super::Missing;\n"),
    ];
    assert_eq!(
        collected_edges(&missing, "ns.app.child"),
        [(
            "local".to_owned(),
            "ns.app".to_owned(),
            "super::Missing".to_owned()
        )]
    );

    // A macro of the parent may give the name: the path still names the parent.
    let macro_super = [
        ("src/lib.rs", "mod child;\nunknown_macro!();\n"),
        ("src/child.rs", "fn f() {\n    super::Missing::foo();\n}\n"),
    ];
    let found = resolve_path(&macro_super, "ns.app.child", "super::Missing::foo");
    assert!(
        matches!(&found, Outcome::Edge(edge) if edge.module == "ns.app"),
        "{found:?}"
    );

    // Above crate root: stays Unknown gap
    let root_super = [("src/lib.rs", "use super::Missing;\n")];
    assert!(matches!(
        resolve_path(&root_super, "ns.app", "super::Missing"),
        Outcome::Unknown(_)
    ));
}

#[test]
fn a_cfg_on_a_use_of_the_parent_keeps_the_written_import() {
    let parent = |gate: &str| {
        let lib = format!("mod child;\n{gate}use std::time::Duration;\n");
        let files = [
            ("crates/Cargo.toml", WORKSPACE),
            ("crates/base/Cargo.toml", BASE),
            ("crates/base/src/lib.rs", ""),
            ("crates/app/Cargo.toml", APP),
            ("crates/app/src/lib.rs", lib.as_str()),
            (
                "crates/app/src/child.rs",
                "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
            ),
        ];
        assert!(run(&files, false).gaps.is_empty());
        collected_edges(&files, "ns.app.child")
    };
    assert!(!parent("").is_empty());
    assert_eq!(parent("#[cfg(unix)]\n"), parent(""));
}

#[test]
fn a_shadowed_crate_name_of_the_parent_stays_unknown() {
    // Shadowed crate name in parent (`struct std;` vs `mod std {}`): never resolves to sysroot `std`
    let shadowed_item = [
        (
            "src/lib.rs",
            "mod child;\nstruct std;\nuse std::time::Duration;\n",
        ),
        (
            "src/child.rs",
            "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    assert!(matches!(
        resolve_path(&shadowed_item, "ns.app.child", "Duration::ZERO"),
        Outcome::Unknown(_)
    ));
    assert!(matches!(
        resolve_path(&shadowed_item, "ns.app.child", "super::Duration"),
        Outcome::Unknown(_)
    ));

    let shadowed_mod = [
        (
            "src/lib.rs",
            "mod child;\nmod std {}\nuse std::time::Duration;\n",
        ),
        (
            "src/child.rs",
            "use super::Duration;\nfn f() {\n    let _ = Duration::ZERO;\n}\n",
        ),
    ];
    assert!(matches!(
        resolve_path(&shadowed_mod, "ns.app.child", "Duration::ZERO"),
        Outcome::Edge(edge) if edge.module == "ns.app"
    ));
}
