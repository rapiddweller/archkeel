// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `rustc_facts.rs`. The signature types that the driver writes (AD-3417), run with the
// real toolchain: `make rustc-facts-e2e`.

use super::{real_tools, REAL};
use crate::rustc_facts::tests::scratch;
use serde_json::Value;

/// The shapes that the driver writes for the signatures of a crate `t` with `source`, by their text.
fn shapes_of(name: &str, source: &str) -> std::collections::BTreeMap<String, Value> {
    let cache = scratch("real-cache");
    let tools = real_tools();
    let dir = scratch(name).canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"t\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), source).unwrap();
    let made = tools
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let run = &made.runs[0];
    let mut shapes = std::collections::BTreeMap::new();
    for unit in &run.units {
        let text = std::fs::read_to_string(run.dir.join(format!("{unit}.jsonl"))).unwrap();
        for line in text.lines() {
            let record: Value = serde_json::from_str(line).unwrap();
            if record["k"] == "signature_type" {
                shapes.insert(
                    record["type"]["text"].as_str().unwrap().to_owned(),
                    record["type"].clone(),
                );
            }
        }
    }
    shapes
}

/// An opaque type with a constraint that is no equality of a type is not stated in part: a bound
/// (`Item: Into<T>`) or a const argument would read as complete if it were dropped.
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn an_opaque_type_with_a_bound_constraint_is_unsupported_not_partial() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let shapes = shapes_of(
        "signature-bounds",
        "pub struct U;\n\
         pub fn bounded<T>(items: impl Iterator<Item: Into<T>>) {}\n\
         pub fn equal(items: impl Iterator<Item = U>) {}\n",
    );
    let bounded = &shapes["impl Iterator<Item: Into<T>>"];
    assert_eq!(
        bounded["binding"],
        serde_json::json!({"binding": "unproven", "cause": "unsupported_form"}),
        "{shapes:#?}"
    );
    assert!(bounded.get("head").is_none(), "{bounded}");
    // The equality constraint of a type is still read: the head and the child stay.
    let equal = &shapes["impl Iterator<Item = U>"];
    assert!(equal.get("head").is_some() && equal["args"].as_array().is_some_and(|a| a.len() == 1));
}

/// The driver names the cause of a generic, `Self` or `impl Trait` signature type (AD-3417).
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn the_driver_names_generic_self_and_impl_trait_signature_types() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("real-cache");
    let tools = real_tools();
    let dir = scratch("signature-causes").canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"t\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub struct Model;\n\
         impl Model {\n\
         pub fn many(items: impl IntoIterator<Item = Self>, id: &Self) -> Self { loop {} }\n\
         pub fn generic<T>(value: T) -> T { value }\n\
         }\n\
         pub trait Shape { fn me(&self) -> Self where Self: Sized; }\n\
         pub fn projected<I: Iterator>(items: I) -> I::Item { loop {} }\n\
         pub struct U;\n\
         pub fn concrete(value: U) -> U { value }\n\
         pub fn qualified(value: std::collections::BTreeMap<String, U>) -> U { loop {} }\n",
    )
    .unwrap();
    let made = tools
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let run = &made.runs[0];
    let mut shapes = std::collections::BTreeMap::new();
    for unit in &run.units {
        let text = std::fs::read_to_string(run.dir.join(format!("{unit}.jsonl"))).unwrap();
        for line in text.lines() {
            let record: Value = serde_json::from_str(line).unwrap();
            if record["k"] == "signature_type" {
                shapes.insert(
                    record["type"]["text"].as_str().unwrap().to_owned(),
                    record["type"].clone(),
                );
            }
        }
    }
    let binding = |shape: &Value| shape["binding"]["binding"].as_str().map(str::to_owned);
    let cause = |shape: &Value| shape["binding"]["cause"].as_str().map(str::to_owned);
    // `Self` in an impl links the struct; `impl Trait` keeps its child.
    assert_eq!(
        binding(&shapes["Self"]),
        Some("source".to_owned()),
        "{shapes:#?}"
    );
    assert_eq!(binding(&shapes["&Self"]), Some("source".to_owned()));
    let opaque = &shapes["impl IntoIterator<Item = Self>"];
    assert_eq!(
        binding(&opaque["args"][0]),
        Some("source".to_owned()),
        "{opaque}"
    );
    // A type parameter, a projection: their own causes, never `hidden`.
    assert_eq!(cause(&shapes["T"]), Some("generic_parameter".to_owned()));
    assert_eq!(
        cause(&shapes["I::Item"]),
        Some("associated_type".to_owned())
    );
    assert!(shapes
        .values()
        .all(|shape| cause(shape).as_deref() != Some("hidden")));
    // Negative control: nearby forms that are NOT a generic, a trait `Self` or a projection. A
    // concrete struct named like a type parameter, and a qualified path, keep their real binding.
    let false_causes = ["generic_parameter", "trait_self", "associated_type"];
    for text in ["U", "std::collections::BTreeMap<String, U>"] {
        let found = &shapes[text];
        let heads = [found, &found["head"]];
        assert!(
            heads
                .iter()
                .all(|shape| !cause(shape).is_some_and(|c| false_causes.contains(&c.as_str()))),
            "{text}: {found}"
        );
    }
    assert_eq!(
        binding(&shapes["U"]),
        Some("source".to_owned()),
        "{:?}",
        shapes["U"]
    );
    assert_eq!(
        binding(&shapes["std::collections::BTreeMap<String, U>"]["head"]),
        Some("imported".to_owned())
    );
    assert_eq!(
        binding(&shapes["std::collections::BTreeMap<String, U>"]["args"][1]),
        Some("source".to_owned())
    );
}
