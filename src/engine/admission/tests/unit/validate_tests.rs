// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The validation of `ingest` on the frozen H-typescript reply (AD-343) and changed copies of it.
//! Each changed copy must fail with the message of the Python check that it ports.

use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Value};

use crate::ingest_reply;

const LIMIT: u64 = 1 << 30;

fn reply() -> Value {
    golden("h-typescript")
}

/// The frozen reply of a TypeScript golden case, with the provenance of a run.
pub(crate) fn golden(case: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../../tests/golden/typescript/{case}.json.gz"));
    let mut text = String::new();
    let file = std::fs::File::open(path).ok();
    if let Some(file) = file {
        let _ = GzDecoder::new(file).read_to_string(&mut text);
    }
    let mut value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    // The golden form drops the provenance of the run (`tests/golden_replies.py`); put it back.
    value["facts"]["adapter"]["version"] = json!("0");
    value["facts"]["adapter"]["code_digest"] = json!("0".repeat(64));
    value["facts"]["runtime"] = json!({"name": "rust", "version": "1.88.0", "required": null,
                                       "requirement_state": "declared"});
    value["facts"]["source"]["git_head"] = json!("a");
    value["facts"]["source"]["dirty"] = json!(false);
    value["facts"]["provider_bindings"] = json!([]);
    value["protocol_version"] = json!("15.0.0");
    // The golden form drops the validation table of the collector (AD-688); put it back.
    value["facts"]["validation"] = serde_json::from_str(include_str!(
        "../../../../../tests/golden/typescript/validation.json"
    ))
    .unwrap_or_default();
    value["provider_sources"] = json!([]);
    value
}

pub(crate) fn compressed(value: &Value) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    let _ = encoder.write_all(value.to_string().as_bytes());
    encoder.finish().unwrap_or_default()
}

/// The refusal of the byte door; the typed door (`ingest_typed`, AD-406) must give the same one.
fn error_of(value: &Value) -> String {
    let bytes = ingest_reply(&compressed(value), LIMIT)
        .err()
        .unwrap_or_default();
    assert_eq!(typed_error_of(value), bytes, "the two front doors differ");
    bytes
}

/// The refusal of the typed door: the decode of the value, then `ingest_typed`.
fn typed_error_of(value: &Value) -> String {
    match serde_json::from_value::<archkeel_facts::envelope::Reply>(value.clone()) {
        Ok(reply) => crate::ingest_typed(reply).err().unwrap_or_default(),
        Err(error) => error.to_string(),
    }
}

fn section(value: &mut Value, name: &str) -> Option<usize> {
    value["facts"]["sections"]
        .as_array()?
        .iter()
        .position(|section| section["name"] == name)
}

/// The records of one section; a missing section gives an empty list, and the case then fails.
fn records<'a>(value: &'a mut Value, name: &str) -> &'a mut Value {
    let index = section(value, name).unwrap_or(usize::MAX);
    &mut value["facts"]["sections"][index]["records"]
}

#[test]
fn the_frozen_reply_passes() -> Result<(), String> {
    let admitted = ingest_reply(&compressed(&reply()), LIMIT)?;
    assert!(!admitted.facts().sections.is_empty());
    Ok(())
}

#[test]
fn replay_and_typed_ingestion_refuse_conflicting_selector_capabilities_in_either_order() {
    for conflict in ["partial", "unsupported"] {
        for statuses in [["supported", conflict], [conflict, "supported"]] {
            let mut value = reply();
            let capabilities = value["facts"]["capabilities"]["constructs"]
                .as_array_mut()
                .expect("construct capabilities");
            capabilities
                .extend(statuses.map(|status| json!({"name": "selector", "status": status})));
            // Let the validation block register the conflict: it cannot override uniqueness.
            let registered: Vec<_> = capabilities
                .iter()
                .map(|entry| json!({"name": entry["name"], "statuses": [entry["status"]]}))
                .collect();
            value["facts"]["validation"]["registered"][0]["constructs"] = json!(registered);
            let error = crate::ingest_reply(&compressed(&value), LIMIT)
                .err()
                .unwrap_or_default();
            assert_eq!(error, "duplicate construct capability", "{statuses:?}");
            assert_eq!(typed_error_of(&value), error, "{statuses:?}");
        }
    }
}

#[test]
fn a_changed_reply_fails_with_the_message_of_the_python_check() {
    type Change = fn(&mut Value);
    let cases: [(&str, Change); 13] = [
        ("duplicate module identity", |v| {
            let files = &mut v["facts"]["files"];
            files[1]["module"] = files[0]["module"].clone();
        }),
        ("duplicate module path", |v| {
            let files = &mut v["facts"]["files"];
            files[1]["rel_path"] = files[0]["rel_path"].clone();
            files[1]["evidence_id"] = files[0]["evidence_id"].clone();
        }),
        ("duplicate evidence id", |v| {
            v["facts"]["evidence"][0]["id"] = json!("");
            v["facts"]["evidence"][1]["id"] = json!("");
        }),
        ("duplicate evidence id", |v| {
            v["facts"]["evidence"][1]["id"] = v["facts"]["evidence"][0]["id"].clone();
        }),
        ("empty evidence id", |v| {
            v["facts"]["evidence"][0]["id"] = json!("");
        }),
        ("duplicate source record id", |v| {
            let first = records(v, "imports")[0].clone();
            if let Some(list) = records(v, "imports").as_array_mut() {
                list.push(first);
            }
        }),
        ("evidence path escapes source snapshot", |v| {
            v["facts"]["evidence"][0]["file"] = json!("../outside/ghost.ts");
        }),
        ("source record evidence disagrees with its module", |v| {
            records(v, "imports")[0]["evidence_ids"] = json!([]);
        }),
        ("each parsed source file needs an observed module", |v| {
            if let Some(files) = v["facts"]["files"].as_array_mut() {
                files.pop();
            }
        }),
        ("each import needs exactly one typed target", |v| {
            if let Some(targets) = v["facts"]["imports"].as_array_mut() {
                targets.pop();
            }
        }),
        ("source sections disagree with declared capabilities", |v| {
            if let Some(names) = v["facts"]["capabilities"]["sections"].as_array_mut() {
                names.push(json!("typing_signals"));
            }
        }),
        // AD-688: the block of the reply registers no such feature.
        (
            "source sections or resolution features are not registered",
            |v| {
                if let Some(features) =
                    v["facts"]["capabilities"]["resolution_features"].as_array_mut()
                {
                    features.push(json!("call-bindings-v1"));
                }
            },
        ),
        ("dangling source evidence reference", |v| {
            records(v, "symbols")[0]["evidence_ids"] = json!(["EVD-missing"]);
        }),
    ];
    for (message, change) in cases {
        let mut value = reply();
        change(&mut value);
        let error = error_of(&value);
        assert!(error.contains(message), "{message}: {error}");
    }
}

fn first_kind(value: &Value) -> String {
    let mut value = value.clone();
    let kind = records(&mut value, "imports")[0]["kind"].clone();
    kind.as_str().unwrap_or_default().to_owned()
}

/// A duplicate record id names the id and the place of each record, so the user can find them.
#[test]
fn a_duplicate_record_id_names_the_places_of_both_records() {
    let mut value = reply();
    let first = records(&mut value, "imports")[0].clone();
    let id = first["id"].as_str().unwrap_or_default().to_owned();
    let evidence = first["evidence_ids"][0].clone();
    let place = value["facts"]["evidence"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == evidence))
        .map(|row| {
            format!(
                "{}:{}",
                row["file"].as_str().unwrap_or_default(),
                row["line"]
            )
        })
        .unwrap_or_default();
    if let Some(list) = records(&mut value, "imports").as_array_mut() {
        list.push(first);
    }
    let error = error_of(&value);
    let kind = first_kind(&value);
    let expected = format!("duplicate source record id {id} ({kind}) at {place} and {place}");
    assert!(error.contains(&expected), "{expected}: {error}");
}

#[test]
fn admission_reads_only_a_complete_compressed_reply() {
    let plain = reply().to_string().into_bytes();
    let error = ingest_reply(&plain, LIMIT).err().unwrap_or_default();
    assert!(error.contains("only the compressed replies"), "{error}");
    let mut trailing = compressed(&reply());
    trailing.push(b' ');
    let error = ingest_reply(&trailing, LIMIT).err().unwrap_or_default();
    assert!(error.contains("trailing data"), "{error}");
    let error = ingest_reply(&compressed(&reply()), 100)
        .err()
        .unwrap_or_default();
    assert!(error.contains("exceeds its 100 byte limit"), "{error}");
}

/// AD-3429: Admission reads only the 15.0.0 reply. The older replies (8 to 14, and the removed
/// archive 16) and any other text, including a newer or a malformed version, are refused by name.
#[test]
fn a_reply_of_an_older_protocol_is_refused() {
    for old in [
        "8.0.0", "9.0.0", "10.0.0", "11.0.0", "12.0.0", "13.0.0", "14.0.0", "16.0.0", "17.0.0",
        "15.0.1", "15", "99.0.0", "", "banana",
    ] {
        let mut value = reply();
        value["protocol_version"] = json!(old);
        let error = ingest_reply(&compressed(&value), LIMIT)
            .err()
            .unwrap_or_default();
        assert!(
            error.contains(&format!("unknown variant `{old}`")),
            "{error}"
        );
    }
    let mut value = reply();
    value["facts"]
        .as_object_mut()
        .map(|facts| facts.remove("validation"));
    let error = ingest_reply(&compressed(&value), LIMIT)
        .err()
        .unwrap_or_default();
    assert!(error.contains("missing field `validation`"), "{error}");
}

#[test]
fn the_typed_door_accepts_the_frozen_reply_and_refuses_a_planted_record() {
    assert_eq!(typed_error_of(&reply()), "");
    // A record that the byte door refuses: an import that cites evidence of no input.
    let mut value = reply();
    records(&mut value, "imports")[0]["evidence_ids"] = json!(["EVD-planted"]);
    let refused = typed_error_of(&value);
    assert!(!refused.is_empty());
    assert_eq!(
        refused,
        ingest_reply(&compressed(&value), LIMIT)
            .err()
            .unwrap_or_default()
    );
}

/// AD-406 review F1: the decode-time refusals of the byte door, enumerated from the code. The
/// decode of a reply has 6 refusals of its own (`Error::custom` in `archkeel-facts` and `decode.rs`
/// aside, which read bytes): `NoEntries` that is not empty (`envelope.rs`), a kind outside its fact
/// data (`macros.rs`), a gap kind that is not known (`sections.rs`), `rule_ids` or `provenance`
/// that is not empty (`record.rs`, two keys), and an analyzer failure outside the area
/// `analysis_coverage` (`record.rs`). Only the last one is a state that a typed value can hold;
/// the other five, and the missing, repeated and unknown keys and words of serde, have no typed
/// form. Its check is a value invariant of the record (`Record::invariants`), which the one
/// validation of Admission runs for both doors. Each typed value below is changed after the
/// decode and goes to the typed door without a second decode.
#[test]
fn each_decode_time_refusal_that_a_typed_value_can_hold_is_refused_by_both_doors() {
    use archkeel_facts::envelope::Reply;
    use archkeel_facts::vocab::{Area, ExceptionName};
    use archkeel_facts::{GapFact, Section};

    fn failure(gap: &mut archkeel_facts::Record<GapFact>) {
        let data = match gap.payload() {
            GapFact::CollectionGap(data)
            | GapFact::SourceResolutionGap(data)
            | GapFact::DynamicImportLimit(data)
            | GapFact::PrivateAttributeAccessLimit(data)
            | GapFact::ExceptionGap { data, .. } => data.clone(),
        };
        gap.data = GapFact::ExceptionGap {
            exception: ExceptionName::SyntaxError,
            data,
        };
        gap.area = Area::Source;
    }
    type Change = fn(&mut Reply);
    let cases: [(&str, Change); 1] = [(
        "an analyzer failure has the area analysis_coverage",
        |reply| {
            let facts = &mut reply.facts;
            let id = facts.coverage.gaps[0].id.clone();
            failure(&mut facts.coverage.gaps[0]);
            for section in &mut facts.sections {
                if let Section::Unknowns(records) = section {
                    records
                        .iter_mut()
                        .filter(|r| r.fact_id() == &id)
                        .for_each(failure);
                }
            }
        },
    )];
    let decoded: Reply = serde_json::from_value(golden("f-typescript-story")).unwrap();
    assert_eq!(crate::ingest_typed(decoded.clone()).err(), None);
    for (reason, change) in cases {
        let mut typed = decoded.clone();
        change(&mut typed);
        let bytes = compressed(&serde_json::to_value(&typed).unwrap());
        let byte_door = ingest_reply(&bytes, LIMIT).err().unwrap_or_default();
        let typed_door = crate::ingest_typed(typed).err().unwrap_or_default();
        assert_eq!(typed_door, reason);
        assert_eq!(byte_door, reason);
    }
}

#[test]
fn an_owned_file_needs_a_selected_input_even_when_coverage_lists_it() {
    use archkeel_facts::envelope::{Input, OwnedFile, Reply, Role};

    let mut typed: Reply = serde_json::from_value(reply()).expect("typed fixture");
    let facts = &mut typed.facts;
    let path = "src/data/part.ts".to_owned();
    facts.owned_files.push(OwnedFile {
        rel_path: path.clone(),
        module: archkeel_facts::ids::ModuleName::new("shop.src.data.part"),
        owner: facts.files[0].module.clone(),
    });
    facts.coverage.selected_files.push(path.clone());
    facts.coverage.files_parsed += 1;
    facts.coverage.files_read += 1;
    facts.inputs.push(Input {
        path,
        digest: "a".repeat(64),
        role: Role::Selected,
    });
    assert!(crate::ingest_typed(typed.clone()).is_ok());

    let mut conflicting = typed.clone();
    let files = &mut conflicting.facts.owned_files;
    files.push(files[0].clone());
    assert_eq!(
        crate::ingest_typed(conflicting).err().as_deref(),
        Some("the owned file src/data/part.ts has no unique owner")
    );

    typed.facts.inputs.last_mut().expect("part").role = Role::Resolution;
    let expected = "an owned file needs a selected input";
    assert_eq!(
        crate::ingest_typed(typed.clone()).err().as_deref(),
        Some(expected)
    );
    typed.facts.inputs.pop();
    assert_eq!(crate::ingest_typed(typed).err().as_deref(), Some(expected));
}

fn limitation(
    reason: &str,
    file: Option<&str>,
    line: Option<i64>,
) -> archkeel_facts::limitation::Limitation {
    use archkeel_facts::limitation::{Cause, Limitation, TypescriptCause};
    Limitation {
        producer_version: "7.1.0".to_owned(),
        cause: Cause::Typescript(TypescriptCause::Diagnostic),
        reason: reason.to_owned(),
        code: None,
        file: file.map(str::to_owned),
        line,
        column: None,
        evidence_ids: Vec::new(),
    }
}

fn admitted_with(limitations: Vec<archkeel_facts::limitation::Limitation>) -> Result<(), String> {
    let mut reply: archkeel_facts::envelope::Reply =
        serde_json::from_value(reply()).map_err(|e| e.to_string())?;
    reply.collection_mut().limitations = Some(limitations);
    crate::ingest_typed(reply).map(|_| ())
}

#[test]
fn a_limitation_is_checked_for_shape_and_never_for_trust() {
    assert_eq!(admitted_with(vec![]), Ok(()));
    assert_eq!(
        admitted_with(vec![
            limitation("one", Some("a.ts"), Some(1)),
            limitation("one", Some("a.ts"), Some(2)),
            limitation("no place", None, None),
        ]),
        Ok(())
    );
    for bad in [
        limitation("  ", None, None),
        limitation("line without file", None, Some(3)),
        limitation("line zero", Some("a.ts"), Some(0)),
    ] {
        let error = admitted_with(vec![bad]).unwrap_err();
        assert!(error.contains("malformed typescript limitation"), "{error}");
    }
    let mut dangling = limitation("cites nothing", Some("a.ts"), Some(1));
    dangling
        .evidence_ids
        .push(archkeel_facts::ids::EvidenceId::new("EV-0000000000000000"));
    assert!(admitted_with(vec![dangling])
        .unwrap_err()
        .contains("dangling source evidence reference"));
}

/// #3055: a written site of a module that the reply does not list is refused, with the module and
/// the place of the site. The graph cannot place such a site in a part, so a rule would drop it.
#[test]
fn a_written_site_of_an_unobserved_module_is_refused_with_its_place() {
    use archkeel_facts::door::{Configuration, Site, Use, WrittenSites};
    let admitted = |source: Option<&str>| {
        let mut reply: archkeel_facts::envelope::Reply =
            serde_json::from_value(reply()).expect("golden reply");
        let collection = reply.collection_mut();
        let module = collection.files[0].module.as_str().to_owned();
        let evidence = collection.evidence[0].clone();
        let site = Site {
            source: source.map_or(module, str::to_owned),
            target_kind: None,
            other_crate: true,
            evidence: evidence.id.as_str().to_owned(),
            identity: None,
            used: Use::External {
                krate: "tempfile".to_owned(),
                identity: "CRATE-tempfile".to_owned(),
                macro_path: None,
            },
        };
        collection.written_sites = Some(WrittenSites {
            unavailable: None,
            complete: true,
            configurations: vec![Configuration {
                name: "check".to_owned(),
                bindings: Vec::new(),
                sites: vec![site],
            }],
            platform_coverage: Vec::new(),
        });
        let place = format!("{}:{}", evidence.file, evidence.line);
        crate::ingest_typed(reply)
            .map(|_| ())
            .map_err(|error| (error, place))
    };
    assert_eq!(admitted(None), Ok(()));
    let (error, place) = admitted(Some("ghost.module")).unwrap_err();
    assert_eq!(
        error,
        format!("source record names an unobserved module: ghost.module at {place}")
    );
}
