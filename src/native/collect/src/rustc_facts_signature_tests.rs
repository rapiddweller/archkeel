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

/// The builder of a shape is a closed list: a path with type and lifetime arguments only, a
/// reference, a slice, `Self`, the primitives and the never type; one plain trait bound for an
/// `impl Trait`. Every other form, argument or constraint makes the WHOLE shape unsupported: there
/// is no exception list per example (the default is unsupported). Each source below is a
/// counter-example of a review; the last group is what stays stated.
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_form_outside_the_closed_list_is_unsupported_and_the_listed_forms_stay_stated() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let shapes = shapes_of(
        "signature-closed-list",
        "pub struct Model;\n\
         pub struct Buf<const N: usize>;\n\
         pub trait Tr<'a> {}\n\
         pub fn const_argument(x: Buf<3>) {}\n\
         pub fn array<const N: usize>(x: Vec<[u8; N]>) {}\n\
         pub fn projection_bound<T: Iterator>(x: T) where T::Item: Clone {}\n\
         pub fn higher_ranked(x: impl for<'a> Tr<'a>) {}\n\
         pub fn outlives<'a>(x: impl Iterator<Item = u8> + 'a) {}\n\
         pub fn object(x: &dyn Iterator<Item = u8>) {}\n\
         pub fn returned() -> impl Iterator<Item: Into<u8>> { std::iter::empty::<u8>() }\n\
         pub fn plain(x: &Model, y: &[Model], z: Vec<Model>, w: impl IntoIterator<Item = Model>) {}\n",
    );
    let cause = |text: &str| shapes[text]["binding"]["cause"].as_str().map(str::to_owned);
    let binding = |text: &str| {
        shapes[text]["binding"]["binding"]
            .as_str()
            .map(str::to_owned)
    };
    // Unsupported as a whole: no head, no child that could read as complete.
    for text in [
        "Buf<3>",
        "impl for<'a> Tr<'a>",
        "impl Iterator<Item = u8> + 'a",
        "&dyn Iterator<Item = u8>",
        "impl Iterator<Item: Into<u8>>",
    ] {
        assert_eq!(
            cause(text).as_deref(),
            Some("unsupported_form"),
            "{text}: {shapes:#?}"
        );
        assert!(shapes[text].get("head").is_none(), "{text}");
    }
    // The array inside `Vec<..>` is an unsupported child, never dropped.
    let array = &shapes["Vec<[u8; N]>"]["args"][0];
    assert_eq!(array["binding"]["cause"], "unsupported_form", "{array}");
    // A type parameter with a projection bound in the where clause stays a generic parameter.
    assert_eq!(cause("T").as_deref(), Some("generic_parameter"));
    // The listed forms are still stated.
    assert_eq!(binding("&Model").as_deref(), Some("source"));
    assert!(shapes["Vec<Model>"].get("head").is_some());
    let opaque = &shapes["impl IntoIterator<Item = Model>"];
    assert!(
        opaque.get("head").is_some() && opaque["args"].as_array().is_some_and(|a| a.len() == 1)
    );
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
