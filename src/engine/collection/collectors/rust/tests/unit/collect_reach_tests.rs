// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The platform premise requires written bindings that join to selected files.

use crate::collect::tests::{APP, BASE, WORKSPACE};
use archkeel_facts::envelope::{Dirty, Profile, Provenance};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::type_reach::{FactsRefusal, RefusalCause};
use archkeel_source::test_tree::Tree;

fn reach(module: &str, file: &str, record: &str) -> crate::type_reach::Announced {
    let mut facts = crate::type_reach_facts::Facts::default();
    let build = serde_json::json!({"k":"build", "test":false});
    let text = format!("{{\"k\":\"str\",\"v\":[\"{module}\",\"{file}\"]}}\n{record}");
    facts.absorb(&build, text.lines()).unwrap();
    let mut linked = crate::type_reach_facts::Facts::default();
    linked.absorb(&build, text.lines()).unwrap();
    facts.analysis_written = Some(linked.written);
    Some(Ok((vec![facts], "aarch64-apple-darwin".to_owned())))
}

const BINDING: &str = r#"{"k":"door_bindings","m":0,"file":1,"key":0,"bindings":[]}"#;
const APP_FILE: &str = "crates/app/src/lib.rs";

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
        protocol_version: Version::V17,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            cargo_metadata: crate::test_cargo::state_for(&tree.path(), &["crates".to_owned()]),
            ..RustSettings::default()
        },
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    super::collect_with(&request, provenance, None, |_, _| announce)
        .typed(Version::V17)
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
                "head":named("Vec", json!({"binding":"builtin", "target":"Vec"})),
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
        .find_map(|row| match row.payload() {
            SymbolFact::Class(class) if class.qualified_name == "ns.app.a.Outcome" => {
                Some(row.fact_id().clone())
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
        Some(TypeShape::Collection { name, args, .. }) if name == "list" && args.first().is_some_and(links)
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
fn a_written_reference_keeps_its_checked_inner_shape() {
    let reply = typed_source(None, "pub fn bytes() -> &'static [u8] { &[] }\n");
    crate::claims::check(&reply.facts, None).unwrap();
}

#[test]
fn field_and_constant_bindings_require_the_same_position_and_type() {
    use archkeel_facts::type_shape::{Binding, TypeShape};
    use archkeel_facts::{Section, SymbolFact};
    use serde_json::json;

    let source =
        "pub struct Row { pub value: i64, pub other: String }\npub const LIMIT: usize = 0;\n";
    let receipt = |line, column, text, binding, target| {
        json!({"k":"signature_type", "module":"app", "at":[APP_FILE,line,column],
            "type":{"text":text,"binding":{"binding":binding,"target":target}}})
    };
    let records = [
        receipt(1, 21, "i64", "builtin", "i64"),
        receipt(1, 37, "String", "imported", "custom::String"),
        receipt(2, 10, "bool", "builtin", "bool"),
    ];
    let records = records
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let reply = typed_source(
        reach("app", APP_FILE, &format!("{BINDING}\n{records}")),
        source,
    );
    crate::claims::check(&reply.facts, None).unwrap();
    let rows = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    assert!(rows.iter().any(|row| matches!(row.payload(), SymbolFact::Class(class)
        if matches!(&class.attribute_declarations[0].shape, Some(TypeShape::Primitive { name, .. }) if name == "integer")
        && matches!(&class.attribute_declarations[1].shape, Some(TypeShape::Named { binding: Binding::Imported { target }, .. }) if target == "custom::String"))));
    assert!(rows.iter().any(|row| matches!(row.payload(), SymbolFact::Constant(value)
        if matches!(&value.annotation_shape, Some(TypeShape::Named { text, binding: Binding::Unproven { .. } }) if text == "usize"))));
}

#[test]
fn a_compiler_application_requires_a_named_head() {
    use crate::type_reach_written::CompilerShape;
    use serde_json::json;

    let head = json!({"text":"Vec","binding":{"binding":"builtin","target":"Vec"}});
    let applied = json!({"text":"Vec<bool>","head":head,"args":[
        {"text":"bool","binding":{"binding":"builtin","target":"bool"}}
    ]});
    assert!(serde_json::from_value::<CompilerShape>(applied.clone()).is_ok());
    let nested = json!({"text":"Vec<bool><u8>","head":applied,"args":[]});
    assert!(serde_json::from_value::<CompilerShape>(nested).is_err());
}

#[test]
fn result_keeps_the_compiler_error_index_and_written_slice() {
    use archkeel_facts::type_shape::{Binding, TypeShape};
    use archkeel_facts::{Section, SymbolFact};
    use serde_json::json;

    let source = "pub fn f() -> Result<&'static [u8], bool> { todo!() }\n";
    let receipt = json!({
        "k":"signature_type", "module":"app", "at":[APP_FILE,1,14], "error_index":1,
        "type":{
            "text":"Result<&'static [u8], bool>",
            "head":{"text":"Result","binding":{"binding":"builtin","target":"Result"}},
            "args":[
                {"text":"&'static [u8]",
                 "head":{"text":"&'static [u8]","binding":{"binding":"builtin","target":"slice"}},
                 "args":[{"text":"u8","binding":{"binding":"builtin","target":"u8"}}]},
                {"text":"bool","binding":{"binding":"builtin","target":"bool"}}
            ]
        }
    });
    let reply = typed_source(
        reach("app", APP_FILE, &format!("{BINDING}\n{receipt}")),
        source,
    );
    crate::claims::check(&reply.facts, None).unwrap();
    let (head, args) = reply
        .facts
        .sections
        .iter()
        .find_map(|section| {
            let Section::Symbols(rows) = section else {
                return None;
            };
            rows.iter().find_map(|row| match row.payload() {
                SymbolFact::Function(call) if call.returns_error_index == Some(1) => {
                    match &call.returns_shape {
                        Some(TypeShape::Applied { head, args, .. }) => Some((head, args)),
                        _ => None,
                    }
                }
                _ => None,
            })
        })
        .expect("compiler identified the error channel");
    assert!(
        matches!(&**head, TypeShape::Named { binding: Binding::Builtin { target }, .. } if target == "result")
    );
    assert!(
        matches!(&args[0], TypeShape::Collection { name, args, .. } if name == "slice"
        && matches!(&args[0], TypeShape::Primitive { name, text } if name == "byte" && text == "u8"))
    );
    assert!(matches!(&args[1], TypeShape::Primitive { name, .. } if name == "bool"));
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
        .find_map(|row| match row.payload() {
            SymbolFact::Class(class) if class.qualified_name == "ns.app.Model" => {
                Some(row.fact_id().clone())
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
            rows.iter().find_map(|row| match row.payload() {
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
            .map(|gap| gap.fact_id().as_str().to_owned())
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
                "head": named("Vec", json!({"binding":"builtin", "target":"Vec"})),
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
    assert!(matches!(
        &call.parameters[1].shape,
        Some(TypeShape::Collection { name, args, .. })
            if name == "list"
                && cause(&args.first().cloned()) == Some(Unproven::UnsupportedForm)
    ));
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

#[cfg(unix)]
fn collect_linked_fixture(
    files: &[(&str, &str)],
    symlinks: &[(&str, &str)],
    scan_root: &str,
    cargo_root: &str,
    announce: impl FnOnce() -> crate::type_reach::Announced,
) -> crate::reply::Collected {
    let tree = Tree::new(files);
    for (link, target) in symlinks {
        let link_path = tree.root.join(link);
        if let Some(parent) = link_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::os::unix::fs::symlink(target, link_path).unwrap();
    }
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec![scan_root.to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            cargo_metadata: crate::test_cargo::state_for(&tree.path(), &[cargo_root.to_owned()]),
            ..RustSettings::default()
        },
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    super::collect_with(&request, provenance, None, |_, _| announce())
}

#[cfg(unix)]
fn linked_gap_titles(collected: &crate::reply::Collected) -> Vec<String> {
    collected
        .gaps
        .iter()
        .filter(|gap| {
            gap.title
                .contains("The compiler reports this linked file under another path")
        })
        .map(|gap| gap.title.clone())
        .collect()
}

#[cfg(unix)]
#[test]
fn linked_module_files_hold_compiler_coverage_while_plain_files_stay_complete() {
    let base_files = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", "pub mod gen;"),
    ];
    let announce_lib = || reach("app", APP_FILE, BINDING);

    // Control: a plain module file stays complete with no linked-file gap.
    let mut plain_files = base_files.to_vec();
    plain_files.push(("crates/app/src/gen.rs", "pub fn g() { base::f(); }"));
    let plain = collect_linked_fixture(&plain_files, &[], "crates", "crates", announce_lib);
    assert!(plain.written_sites.as_ref().unwrap().complete);
    assert!(linked_gap_titles(&plain).is_empty());

    // Symlinked file outside scan root (ignored or untracked-under-root target): held with gap.
    let mut file_link = base_files.to_vec();
    file_link.push(("gen/gen.rs", "pub fn g() { base::f(); }"));
    let linked_file = collect_linked_fixture(
        &file_link,
        &[("crates/app/src/gen.rs", "../../../gen/gen.rs")],
        "crates",
        "crates",
        announce_lib,
    );
    assert!(!linked_file.written_sites.as_ref().unwrap().complete);
    assert_eq!(
        linked_gap_titles(&linked_file),
        vec!["The compiler reports this linked file under another path: crates/app/src/gen.rs"]
    );

    // Symlinked directory outside scan root: held with gap naming the module file inside it.
    let mut dir_link = base_files.to_vec();
    dir_link.push(("gen_dir/mod.rs", "pub fn g() { base::f(); }"));
    let linked_dir = collect_linked_fixture(
        &dir_link,
        &[("crates/app/src/gen", "../../../gen_dir")],
        "crates",
        "crates",
        announce_lib,
    );
    assert!(!linked_dir.written_sites.as_ref().unwrap().complete);
    assert_eq!(
        linked_gap_titles(&linked_dir),
        vec!["The compiler reports this linked file under another path: crates/app/src/gen/mod.rs"]
    );

    // Without compiler facts, no compiler-path mismatch gap is emitted.
    let without_facts = collect_linked_fixture(
        &file_link,
        &[("crates/app/src/gen.rs", "../../../gen/gen.rs")],
        "crates",
        "crates",
        || None,
    );
    assert!(linked_gap_titles(&without_facts).is_empty());
}

#[cfg(unix)]
#[test]
fn symlinked_member_directory_and_scan_root_report_real_vs_listed_paths() {
    let files = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", "pub fn g() {}"),
    ];
    let announce_lib = || reach("app", APP_FILE, BINDING);

    // Member link sorting after its target: walk deduplicates to `crates/app/src/lib.rs`, no gap.
    let member_link = collect_linked_fixture(
        &files,
        &[("crates/zapp", "app")],
        "crates",
        "crates",
        announce_lib,
    );
    assert!(member_link.written_sites.as_ref().unwrap().complete);
    assert!(linked_gap_titles(&member_link).is_empty());

    // Symlinked subdirectory scan root: Cargo reports the real member path, so the listed files
    // sit outside any module tree and hold compiler coverage as incomplete.
    let root_link = collect_linked_fixture(
        &files,
        &[("crates_link", "crates")],
        "crates_link",
        "crates",
        announce_lib,
    );
    assert!(!root_link.written_sites.as_ref().unwrap().complete);
    assert!(root_link
        .gaps
        .iter()
        .any(|gap| gap.title == "Source file is in no module tree: crates_link/app/src/lib.rs"));

    // Member link sorting before its target: Cargo canonicalizes the path, so if the link path is
    // walked as the module file, the mismatch holds coverage with a gap.
    let early_member_files = [
        (
            "crates/Cargo.toml",
            "[workspace]\nmembers = [\"base\", \"aapp\"]\nexclude = [\"app\"]\n\
             [workspace.dependencies]\nbase = { path = \"base\", package = \"base-crate\" }\n",
        ),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", "pub fn g() {}"),
    ];
    let early_member = collect_linked_fixture(
        &early_member_files,
        &[("crates/aapp", "app")],
        "crates",
        "crates",
        announce_lib,
    );
    assert!(!early_member.written_sites.as_ref().unwrap().complete);
    assert!(
        early_member.gaps.iter().any(|gap| {
            gap.title.contains("crates/aapp/src/lib.rs")
                || gap.title.contains("crates/app/src/lib.rs")
        }),
        "gaps: {:?}",
        early_member
            .gaps
            .iter()
            .map(|g| &g.title)
            .collect::<Vec<_>>()
    );
}
