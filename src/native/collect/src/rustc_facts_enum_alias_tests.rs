// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `rustc_facts.rs`. Real-compiler controls for enum type-alias re-export preservation
// and same-module enum variant imports. Run with `cargo test --locked -p archkeel-collect enum_alias -- --ignored`.

use super::{real_tools, REAL};
use crate::rustc_facts::tests::scratch;
use serde_json::Value;
use std::path::Path;

const PROVIDER_LIB: &str = "\
pub mod internal {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum PublicEnum {
        Variant,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum PrivateEnum {
        Secret,
    }
}
pub use internal::PublicEnum;
pub mod flags { pub struct Flag; }
pub struct Order { pub total: u32 }
impl Order { pub fn amount(&self) -> u32 { self.total } }
";

const CONSUMER_HEAD: &str = "\
pub use provider::PublicEnum as Status;
pub(crate) type RuleVerdict = Status;
";

const CONSUMER_LIB: &str = "\
mod head;
pub use provider::PublicEnum as Alias;
type Local = Alias;

enum Own {
    A,
    B,
}

pub fn via_local_alias() -> Local {
    Local::Variant
}

pub fn via_cross_module_alias(v: head::RuleVerdict) -> bool {
    matches!(v, head::RuleVerdict::Variant)
}

pub fn via_same_module_enum_use() -> u8 {
    use Own::{A, B};
    match A {
        A => 1,
        B => 2,
    }
}

pub fn via_direct_private() -> provider::internal::PrivateEnum {
    provider::internal::PrivateEnum::Secret
}

pub fn via_aliased_private() -> bool {
    use provider::internal::PrivateEnum as PrivAlias;
    type PrivLocal = PrivAlias;
    matches!(PrivLocal::Secret, PrivLocal::Secret)
}

pub use provider::{PublicEnum as Grouped, internal::{PrivateEnum as Nested}};
type GroupedType = Grouped;
type NestedType = Nested;
pub fn via_group() -> GroupedType { GroupedType::Variant }
pub fn via_nested() -> NestedType { NestedType::Secret }
pub use provider::{flags::*};
use provider::Order as Invoice;
pub fn read(order: &Invoice) -> u32 {
    order.total + order.amount()
}
";

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

struct ConsumerSites {
    entries: Vec<(u64, String, String)>,
    unresolved: Vec<(u64, String)>,
    publications: std::collections::BTreeSet<String>,
}

fn collect_consumer_entries(dir: &Path) -> ConsumerSites {
    write(
        dir,
        "Cargo.toml",
        "[workspace]\nmembers = [\"provider\", \"consumer\"]\nresolver = \"2\"\n",
    );
    write(
        dir,
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"consumer\"\nversion = \"0.0.0\"\ndependencies = [\n \"provider\",\n]\n\n\
         [[package]]\nname = \"provider\"\nversion = \"0.0.0\"\n",
    );
    write(
        dir,
        "provider/Cargo.toml",
        "[package]\nname = \"provider\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    );
    write(dir, "provider/src/lib.rs", PROVIDER_LIB);
    write(
        dir,
        "consumer/Cargo.toml",
        "[package]\nname = \"consumer\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
         [dependencies]\nprovider = { path = \"../provider\" }\n",
    );
    write(dir, "consumer/src/head.rs", CONSUMER_HEAD);
    write(dir, "consumer/src/lib.rs", CONSUMER_LIB);

    let cache = scratch("enum-alias-cache");
    let tools = real_tools();
    let made = tools
        .produce(dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let run = &made.runs[0];
    let mut entries = Vec::new();
    let mut selected = std::collections::BTreeSet::new();
    let mut unresolved = Vec::new();
    let mut publications = std::collections::BTreeSet::new();
    for unit in &run.units {
        if !unit.starts_with("consumer-") {
            continue;
        }
        let text = std::fs::read_to_string(run.dir.join(format!("{unit}.jsonl"))).unwrap();
        let mut lines = text.lines();
        let _build: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        let names: Vec<String> = serde_json::from_str::<Value>(lines.next().unwrap()).unwrap()["v"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        for line in lines {
            let rec: Value = serde_json::from_str(line).unwrap();
            if rec["k"] != "door_site" {
                continue;
            }
            let file = &names[rec["file"].as_u64().unwrap() as usize];
            if !file.ends_with("consumer/src/lib.rs") {
                continue;
            }
            let line_no = rec["line"].as_u64().unwrap();
            if rec["site"].is_null() {
                unresolved.push((line_no, rec["cause"].as_str().unwrap_or("").to_owned()));
                continue;
            }
            let Some(site) = rec["site"].as_array() else {
                continue;
            };
            if site[0] == 1 && names[site[3].as_u64().unwrap() as usize] == "Order" {
                assert_ne!(site[4], site[5]);
                let member = names[site[10].as_u64().unwrap() as usize].clone();
                assert_eq!(site[11].as_bool(), Some(member == "total"), "{member}");
                selected.insert(member);
            }
            if site.first().and_then(Value::as_u64) == Some(0) {
                let module = names[site[1].as_u64().unwrap() as usize].clone();
                let name = site[3]
                    .as_u64()
                    .map(|idx| names[idx as usize].clone())
                    .unwrap_or_default();
                entries.push((line_no, module, name));
            } else if site.first().and_then(Value::as_u64) == Some(2) {
                publications.insert(names[site[1].as_u64().unwrap() as usize].clone());
            }
        }
    }
    assert_eq!(selected, ["amount".to_owned(), "total".to_owned()].into());
    ConsumerSites {
        entries,
        unresolved,
        publications,
    }
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn enum_type_alias_preserves_facade_and_keeps_private_submodule_fail() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let workspace = scratch("enum-alias-workspace");
    let dir = workspace.canonicalize().unwrap();
    let ConsumerSites {
        entries,
        unresolved,
        publications,
    } = collect_consumer_entries(&dir);

    // Positive control 1: `Local::Variant` (line 11) resolves through `provider:PublicEnum`,
    // NOT `provider::internal:PublicEnum`.
    let local_entries: Vec<_> = entries.iter().filter(|(ln, _, _)| *ln == 11).collect();
    assert!(
        local_entries
            .iter()
            .any(|(_, m, n)| m == "provider" && n == "PublicEnum"),
        "expected provider:PublicEnum at line 11, got {local_entries:?}"
    );
    assert!(
        local_entries
            .iter()
            .all(|(_, m, _)| m != "provider::internal"),
        "must not leak private submodule at line 11, got {local_entries:?}"
    );

    // Positive control 2: cross-module `head::RuleVerdict::Variant` (line 15) resolves through
    // `provider:PublicEnum`, NOT `provider::internal:PublicEnum`.
    let cross_entries: Vec<_> = entries.iter().filter(|(ln, _, _)| *ln == 15).collect();
    assert!(
        cross_entries
            .iter()
            .any(|(_, m, n)| m == "provider" && n == "PublicEnum"),
        "expected provider:PublicEnum at line 15, got {cross_entries:?}"
    );
    assert!(
        cross_entries
            .iter()
            .all(|(_, m, _)| m != "provider::internal"),
        "must not leak private submodule at line 15, got {cross_entries:?}"
    );

    // Positive control 3: same-module `use Own::{A, B};` (line 19) emits zero unresolved sites.
    assert!(
        unresolved.is_empty(),
        "unexpected unresolved sites in consumer: {unresolved:?}"
    );

    // Negative control 1: direct `provider::internal::PrivateEnum::Secret` (line 27) MUST resolve
    // to `provider::internal:PrivateEnum` (no false PASS).
    let direct_priv: Vec<_> = entries.iter().filter(|(ln, _, _)| *ln == 27).collect();
    assert!(
        direct_priv
            .iter()
            .any(|(_, m, n)| m == "provider::internal" && n == "PrivateEnum"),
        "expected provider::internal:PrivateEnum at line 27, got {direct_priv:?}"
    );

    // Negative control 2: aliased private import `PrivLocal::Secret` (line 33) MUST still resolve
    // to `provider::internal:PrivateEnum` (no false PASS).
    let alias_priv: Vec<_> = entries.iter().filter(|(ln, _, _)| *ln == 33).collect();
    assert!(
        alias_priv
            .iter()
            .any(|(_, m, n)| m == "provider::internal" && n == "PrivateEnum"),
        "expected provider::internal:PrivateEnum at line 33, got {alias_priv:?}"
    );

    let grouped: std::collections::BTreeSet<_> = entries
        .iter()
        .filter(|(line, _, name)| (36..=41).contains(line) && !name.is_empty())
        .map(|(line, module, name)| (*line, module.as_str(), name.as_str()))
        .collect();
    assert_eq!(
        grouped,
        [
            (36, "provider", "PublicEnum"),
            (36, "provider::internal", "PrivateEnum"),
            (39, "provider", "PublicEnum"),
            (40, "provider::internal", "PrivateEnum"),
            (41, "provider::flags", "Flag"),
        ]
        .into(),
        "publications {publications:?}"
    );
    assert_eq!(
        publications,
        ["Alias", "Flag", "Grouped", "Nested"]
            .map(str::to_owned)
            .into()
    );
}
