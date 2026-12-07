// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The platform premise requires written bindings that join to selected files.

use crate::collect::tests::{APP, BASE, WORKSPACE};
use archkeel_facts::envelope::{Dirty, Profile, Provenance};
use archkeel_facts::request::{RustRequest, RustSettings, Scope, Snapshot};
use archkeel_facts::type_reach::{FactsRefusal, RefusalCause};
use archkeel_snapshot::test_tree::Tree;
use archkeel_wire::protocol::Version;

fn reach(module: &str, file: &str, record: &str) -> crate::type_reach::Announced {
    let mut facts = crate::type_reach_facts::Facts::default();
    let text = format!(
        "{{\"k\":\"build\",\"test\":false}}\n{{\"k\":\"str\",\"v\":[\"{module}\",\"{file}\"]}}\n{record}"
    );
    facts.absorb(&text).unwrap();
    let mut linked = crate::type_reach_facts::Facts::default();
    linked.absorb(&text).unwrap();
    facts.analysis_written = Some(linked.written);
    Some(Ok((vec![facts], "aarch64-apple-darwin".to_owned())))
}

const BINDING: &str = r#"{"k":"door_bindings","m":0,"file":1,"key":0,"bindings":[]}"#;
const APP_FILE: &str = "crates/app/src/lib.rs";

#[test]
fn saved_reply_reads_the_written_site_extension() {
    let reply = typed(reach("app", APP_FILE, BINDING));
    let mut archive = serde_json::to_value(&reply).unwrap();
    archive["protocol_version"] = serde_json::json!("14.0.0");
    archive["facts"]["written_sites"] =
        serde_json::to_value(reply.facts.written_sites.unwrap()).unwrap();
    let saved: archkeel_facts::envelope::Reply = serde_json::from_value(archive).unwrap();
    assert!(saved.facts.written_sites.unwrap().complete);
}

fn typed(announce: crate::type_reach::Announced) -> archkeel_facts::envelope::Reply {
    typed_source(announce, "pub fn g() {}")
}

fn typed_source(
    announce: crate::type_reach::Announced,
    source: &str,
) -> archkeel_facts::envelope::Reply {
    let tree = Tree::new(&[
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", source),
    ]);
    let request = RustRequest {
        protocol_version: Version::V8,
        snapshot: Snapshot {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {},
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    crate::collect::collect_with(&request, provenance, None, |_, _| announce)
        .typed(Version::V8)
        .unwrap()
}

#[test]
fn signature_shapes_link_only_the_exact_compiler_definition() {
    use archkeel_facts::ids::FactId;
    use archkeel_facts::type_shape::{Binding, TypeShape, Unproven};
    use archkeel_facts::{Section, SymbolFact};
    use serde_json::json;

    let source = "\
mod a { pub struct Outcome; }
mod b { pub struct Outcome; }
pub fn find<F>(first: &a::Outcome, disputed: Outcome, f: F) -> Vec<a::Outcome> { Vec::new() }
";
    let receipt = |column, shape| json!({"k":"signature_type", "module":"app", "at":[APP_FILE,3,column], "type":shape});
    let outcome =
        |module, line| json!({"binding":"source", "module":module, "at":[APP_FILE,line,19]});
    let named = |text, binding| json!({"text":text, "binding":binding});
    let mut records: Vec<_> = [
        receipt(22, named("&a::Outcome", outcome("app::a", 1))),
        receipt(45, named("Outcome", outcome("app::a", 1))),
        receipt(45, named("Outcome", outcome("app::b", 2))),
        receipt(
            57,
            named(
                "F",
                json!({"binding":"unproven", "cause":"generic_parameter"}),
            ),
        ),
        receipt(
            63,
            json!({
                "text":"Vec<a::Outcome>",
                "head":named("Vec", json!({"binding":"imported", "target":"alloc::vec::Vec"})),
                "args":[named("a::Outcome", outcome("app::a", 1))],
            }),
        ),
    ]
    .iter()
    .map(serde_json::Value::to_string)
    .collect();
    records.insert(0, BINDING.to_owned());
    let mut reply = typed_source(reach("app", APP_FILE, &records.join("\n")), source);
    crate::claims::check(&reply.facts, None).unwrap();
    let rows = reply
        .facts
        .sections
        .iter_mut()
        .find_map(|section| {
            if let Section::Symbols(rows) = section {
                Some(rows)
            } else {
                None
            }
        })
        .unwrap();
    let expected = rows
        .iter()
        .find_map(|row| match &row.data {
            SymbolFact::Class(class) if class.qualified_name == "ns.app.a.Outcome" => {
                Some(row.id.clone())
            }
            _ => None,
        })
        .unwrap();
    let call = rows
        .iter_mut()
        .find_map(|row| match &mut row.data {
            SymbolFact::Function(call) if call.name == "find" => Some(call),
            _ => None,
        })
        .unwrap();
    let links = |shape: &TypeShape| {
        matches!(shape, TypeShape::Named {
        binding: Binding::Defined { definition_id: Some(id), .. },
        ..
    } if id == &expected)
    };
    assert!(links(call.parameters[0].shape.as_ref().unwrap()));
    for (parameter, expected) in call.parameters[1..]
        .iter()
        .zip([Unproven::NotSole, Unproven::GenericParameter])
    {
        assert!(matches!(
            parameter.shape,
            Some(TypeShape::Named { binding: Binding::Unproven { cause }, .. }) if cause == expected
        ));
    }
    assert!(matches!(
        &call.returns_shape,
        Some(TypeShape::Applied { args, .. }) if args.first().is_some_and(links)
    ));
    if let Some(TypeShape::Named {
        binding: Binding::Defined { definition_id, .. },
        ..
    }) = &mut call.parameters[0].shape
    {
        *definition_id = Some(FactId::new("RSDEF-absent"));
    }
    assert!(crate::claims::check(&reply.facts, None)
        .unwrap_err()
        .contains("invalid Rust signature claim"));
}

#[test]
fn self_links_its_impl_type_and_impl_trait_keeps_its_children() {
    use archkeel_facts::type_shape::{Binding, TypeShape};
    use archkeel_facts::{Section, SymbolFact};
    use serde_json::json;

    let source = "\
pub struct Model;
impl Model { pub fn many(items: impl IntoIterator<Item = Self>, id: &Self) -> Self { loop {} } }
";
    let line = source.lines().nth(1).unwrap();
    let col = |needle: &str| i64::try_from(line.find(needle).unwrap()).unwrap();
    let receipt = |column, shape| json!({"k":"signature_type", "module":"app", "at":[APP_FILE,2,column], "type":shape});
    let named = |text, binding| json!({"text":text, "binding":binding});
    let model = || json!({"binding":"source", "module":"app", "at":[APP_FILE,1,11]});
    let opaque = "impl IntoIterator<Item = Self>";
    let records = [
        BINDING.to_owned(),
        receipt(
            col(opaque),
            json!({
                "text": opaque,
                "head": named("IntoIterator", json!({"binding":"imported", "target":"core::iter::IntoIterator"})),
                "args": [named("Self", model())],
            }),
        )
        .to_string(),
        receipt(col("&Self"), named("&Self", model())).to_string(),
        receipt(col("-> Self") + 3, named("Self", model())).to_string(),
    ];
    let mut reply = typed_source(reach("app", APP_FILE, &records.join("\n")), source);
    crate::claims::check(&reply.facts, None).unwrap();
    let rows = reply
        .facts
        .sections
        .iter_mut()
        .find_map(|section| {
            if let Section::Symbols(rows) = section {
                Some(rows)
            } else {
                None
            }
        })
        .unwrap();
    let model_id = rows
        .iter()
        .find_map(|row| match &row.data {
            SymbolFact::Class(class) if class.qualified_name == "ns.app.Model" => {
                Some(row.id.clone())
            }
            _ => None,
        })
        .unwrap();
    let call = rows
        .iter_mut()
        .find_map(|row| match &mut row.data {
            SymbolFact::Method(call) | SymbolFact::Function(call) if call.name == "many" => {
                Some(call)
            }
            _ => None,
        })
        .unwrap();
    let defined = |shape: &TypeShape| {
        matches!(shape, TypeShape::Named {
            binding: Binding::Defined { definition_id: Some(id), .. }, ..
        } if id == &model_id)
    };
    let applied = call.parameters[0].shape.as_ref();
    assert!(
        matches!(applied, Some(TypeShape::Applied { .. })),
        "impl Trait is an applied shape"
    );
    let Some(TypeShape::Applied { args, .. }) = applied else {
        return;
    };
    assert!(
        defined(&args[0]),
        "the Self inside impl Trait links its type"
    );
    assert!(defined(call.parameters[1].shape.as_ref().unwrap()));
    assert!(defined(call.returns_shape.as_ref().unwrap()));
}

#[test]
fn a_reply_with_bound_written_facts_names_the_host() {
    let reply = typed(reach("app", APP_FILE, BINDING));
    assert!(reply.facts.written_sites.unwrap().complete);
    assert!(reply
        .facts
        .scope_premise
        .unwrap()
        .contains("host target aarch64-apple-darwin"));
}

#[test]
fn saved_written_sites_keep_the_compiler_inventory_and_refuse_corruption() {
    let records = concat!(
        r#"{"k":"door_bindings","m":0,"file":1,"key":0,"bindings":[]}"#,
        "\n",
        r#"{"k":"door_site","from":0,"file":1,"line":1,"col":0,"end_line":1,"site":null,"cause":"generic_or_virtual"}"#
    );
    let live = typed(reach("app", APP_FILE, records));
    let written = live.facts.written_sites.as_ref().unwrap();
    assert!(written.complete);
    assert!(written
        .configurations
        .iter()
        .any(|config| !config.sites.is_empty()));
    let mut archive = serde_json::to_value(&live).unwrap();
    archive["protocol_version"] = serde_json::json!("14.0.0");
    archive["facts"]["written_sites"] = serde_json::to_value(written).unwrap();
    let saved: archkeel_facts::envelope::Reply = serde_json::from_value(archive.clone()).unwrap();
    assert_eq!(saved.facts.written_sites.as_ref(), Some(written));

    archive["facts"]
        .as_object_mut()
        .unwrap()
        .remove("written_sites");
    let old: archkeel_facts::envelope::Reply = serde_json::from_value(archive.clone()).unwrap();
    assert!(old.facts.written_sites.is_none());

    archive["facts"]["written_sites"] = serde_json::json!({
        "complete": true,
        "configurations": [{"name": "default", "bindings": [], "sites": [{"source": 42}]}]
    });
    assert!(serde_json::from_value::<archkeel_facts::envelope::Reply>(archive).is_err());
}

#[test]
fn old_reply_has_no_written_coverage_and_corrupt_inventory_is_refused() {
    let live = typed(reach("app", APP_FILE, BINDING));
    let mut old = serde_json::to_value(&live).unwrap();
    let facts = old["facts"].as_object_mut().unwrap();
    facts.remove("written_sites");
    let read: archkeel_facts::envelope::Reply = serde_json::from_value(old.clone()).unwrap();
    assert!(read.facts.written_sites.is_none());
    old["facts"]["written_sites"] = serde_json::json!({
        "complete": true,
        "configurations": [{"name": "default", "bindings": [], "sites": [{"source": 42}]}]
    });
    assert!(serde_json::from_value::<archkeel_facts::envelope::Reply>(old).is_err());
}

#[test]
fn bound_written_facts_do_not_complete_an_unavailable_release_matrix() {
    // The matrix is unavailable only when the producer gives no analysis run (`rustc_facts_indirect.rs`
    // `build`: `complete = matrix.is_ok()` and the runs come from the same matrix), so no analysis is bound.
    let (mut facts, host) = reach("app", APP_FILE, BINDING).unwrap().unwrap();
    facts[0].analysis_written = None;
    let written = typed(Some(Ok((facts, host)))).facts.written_sites.unwrap();
    assert!(!written.complete);
    assert_eq!(written.configurations.len(), 1);
}

#[test]
fn a_reply_without_facts_names_no_host() {
    assert!(!typed(None)
        .facts
        .scope_premise
        .unwrap()
        .contains("host target"));
}

#[test]
fn unavailable_facts_name_no_host() {
    let failed = typed(Some(Err(FactsRefusal::new(
        RefusalCause::CargoCheckFailed,
        "cargo check failed",
    ))));
    assert!(!failed.facts.scope_premise.unwrap().contains("host target"));
}

#[test]
fn a_failed_check_keeps_each_written_type_unproven() {
    use archkeel_facts::door::Unavailability;
    use archkeel_facts::type_shape::{Binding, TypeShape, Unproven};
    use archkeel_facts::{Section, SymbolFact};

    let failed = FactsRefusal::new(
        RefusalCause::CargoCheckFailed,
        "the type path is unresolved",
    );
    let reply = typed_source(
        Some(Err(failed)),
        "pub struct Outcome;\npub fn read(value: missing::Outcome) -> Outcome { Outcome }\n",
    );
    assert_eq!(
        reply.facts.written_sites.as_ref().unwrap().unavailable,
        Some(Unavailability::Failed {
            cause: RefusalCause::CargoCheckFailed,
        }),
    );
    let call = reply
        .facts
        .sections
        .iter()
        .find_map(|section| {
            let Section::Symbols(rows) = section else {
                return None;
            };
            rows.iter().find_map(|row| match &row.data {
                SymbolFact::Function(call) if call.name == "read" => Some(call),
                _ => None,
            })
        })
        .unwrap();
    for (shape, text) in [
        (&call.parameters[0].shape, "missing::Outcome"),
        (&call.returns_shape, "Outcome"),
    ] {
        assert_eq!(
            shape.as_ref(),
            Some(&TypeShape::Named {
                text: text.to_owned(),
                binding: Binding::Unproven {
                    cause: Unproven::MissingCompilerEvidence,
                },
            })
        );
    }
    assert!(reply.protocol_version.has_rust_signature_types());
    crate::claims::check(&reply.facts, None).unwrap();
}

#[test]
fn legacy_names_and_unmatched_bindings_do_not_prove_coverage() {
    let legacy = r#"{"k":"mod","m":0}"#;
    for facts in [
        reach("app", APP_FILE, legacy),
        reach("other", APP_FILE, BINDING),
        reach("app", "elsewhere/src/lib.rs", BINDING),
    ] {
        let reply = typed(facts);
        assert!(!reply.facts.scope_premise.unwrap().contains("host target"));
        assert!(!reply.facts.written_sites.unwrap().complete);
    }
}

#[test]
fn rewording_a_compiler_refusal_leaves_every_gap_id_unchanged() {
    let denied = |text: &str| {
        Some(Err(FactsRefusal::new(
            RefusalCause::OperatorNotAllowed,
            text,
        )))
    };
    let first = typed(denied("the operator did not allow type reach"));
    let second = typed(denied("the operator has not enabled compiler facts"));
    let ids = |reply: &archkeel_facts::envelope::Reply| {
        reply
            .facts
            .coverage
            .gaps
            .iter()
            .map(|gap| gap.id.as_str().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_ne!(first.facts.coverage.gaps, second.facts.coverage.gaps);
    assert_eq!(ids(&first), ids(&second));
}

/// A form that the driver does not state (`unsupported_form`, `closed list` of the driver) reaches
/// the reply as an unproven shape: it links no definition, and the claim check accepts it as a claim
/// of nothing. A link that no published definition backs is refused (the claim check fails closed).
#[test]
fn an_unsupported_signature_form_links_nothing_and_passes_the_claim_check() {
    use archkeel_facts::type_shape::{Binding, TypeShape, Unproven};
    use archkeel_facts::{Section, SymbolFact};
    use serde_json::json;

    let source = "pub fn forms(a: impl Iterator<Item: Into<u8>>, b: Vec<[u8; 3]>) {}\n";
    let unsupported = json!({"binding": "unproven", "cause": "unsupported_form"});
    let named = |text, binding| json!({"text": text, "binding": binding});
    let receipt = |column, shape| json!({"k":"signature_type", "module":"app", "at":[APP_FILE,1,column], "type":shape});
    let mut records: Vec<_> = [
        receipt(
            16,
            named("impl Iterator<Item: Into<u8>>", unsupported.clone()),
        ),
        receipt(
            50,
            json!({
                "text": "Vec<[u8; 3]>",
                "head": named("Vec", json!({"binding":"imported", "target":"alloc::vec::Vec"})),
                "args": [named("[u8; 3]", unsupported)],
            }),
        ),
    ]
    .iter()
    .map(serde_json::Value::to_string)
    .collect();
    records.insert(0, BINDING.to_owned());
    let mut reply = typed_source(reach("app", APP_FILE, &records.join("\n")), source);
    crate::claims::check(&reply.facts, None).unwrap();
    let rows = reply
        .facts
        .sections
        .iter_mut()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    let call = rows
        .iter_mut()
        .find_map(|row| match &mut row.data {
            SymbolFact::Function(call) if call.name == "forms" => Some(call),
            _ => None,
        })
        .unwrap();
    let cause = |shape: &Option<TypeShape>| match shape {
        Some(TypeShape::Named {
            binding: Binding::Unproven { cause },
            ..
        }) => Some(*cause),
        _ => None,
    };
    assert_eq!(
        cause(&call.parameters[0].shape),
        Some(Unproven::UnsupportedForm)
    );
    let Some(TypeShape::Applied { head, args, .. }) = &call.parameters[1].shape else {
        panic!("Vec<[u8; 3]> keeps its head");
    };
    assert!(matches!(
        head.as_ref(),
        TypeShape::Named {
            binding: Binding::Imported { .. },
            ..
        }
    ));
    assert_eq!(
        cause(&Some(args[0].clone())),
        Some(Unproven::UnsupportedForm)
    );
    // A guessed link on the unsupported form is a claim that no definition backs: refused.
    call.parameters[0].shape = Some(TypeShape::Named {
        text: "impl Iterator<Item: Into<u8>>".to_owned(),
        binding: Binding::Defined {
            target: "ns.app.Guess".to_owned(),
            definition_id: Some(archkeel_facts::ids::FactId::new("RSDEF-guess")),
        },
    });
    assert!(crate::claims::check(&reply.facts, None)
        .unwrap_err()
        .contains("invalid Rust signature claim"));
}
