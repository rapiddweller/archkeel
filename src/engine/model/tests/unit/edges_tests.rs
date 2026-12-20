// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Import decoding and its rule evidence in slice S2.

use std::io::{Read, Write};
use std::iter::empty;

use archkeel_facts::envelope::{Reply, Target};
use archkeel_facts::ids::{EvidenceId, FactId, PackageName};
use archkeel_facts::Record;
use archkeel_facts::{GapFact, ImportFact, Section};
use flate2::read::GzDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::imports::{split, Import, Resolved};

#[path = "edge_aggregation_tests.rs"]
mod aggregation;

/// The typed facts of the frozen H-typescript reply (AD-343).
pub(crate) fn golden() -> Option<Reply> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../tests/golden/typescript/h-typescript.json.gz"
    );
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).ok()?)
        .read_to_string(&mut text)
        .ok()?;
    // The edits of `eval_tests.rs`: admission accepts the frozen reply with them.
    let mut value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let facts = &mut value["facts"];
    facts["adapter"]["version"] = serde_json::json!("0");
    facts["adapter"]["code_digest"] = serde_json::json!("0".repeat(64));
    facts["runtime"] = serde_json::json!({"name": "rust", "version": "1.88.0",
        "required": null, "requirement_state": "declared"});
    facts["source"]["git_head"] = serde_json::json!("a");
    facts["source"]["dirty"] = serde_json::json!(false);
    facts["provider_bindings"] = serde_json::json!([]);
    value["protocol_version"] = serde_json::json!("15.0.0");
    // The golden form drops the validation table of the collector (AD-688); put it back.
    value["facts"]["validation"] = serde_json::from_str(include_str!(
        "../../../../../tests/golden/typescript/validation.json"
    ))
    .unwrap_or_default();
    value["provider_sources"] = serde_json::json!([]);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(value.to_string().as_bytes()).ok()?;
    let bytes = encoder.finish().ok()?;
    let ingested = archkeel_admission::ingest_reply(&bytes, 1 << 30).ok()?;
    Some(ingested.reply().clone())
}

fn import_records(reply: &mut Reply) -> Option<&mut Vec<Record<ImportFact>>> {
    reply
        .facts
        .sections
        .iter_mut()
        .find_map(|section| match section {
            Section::Imports(records) => Some(records),
            _ => None,
        })
}

/// The golden reply with its first import unresolved; the id and site of that import.
pub(crate) fn unresolved() -> Option<(Reply, String, String, Vec<EvidenceId>)> {
    let mut reply = golden()?;
    let record = import_records(&mut reply)?.first()?.clone();
    let id = record.fact_id().as_str().to_owned();
    let target = reply
        .facts
        .imports
        .iter_mut()
        .find(|target| target.import_id().as_str() == id)?;
    *target = Target::Unresolved {
        import_id: FactId::new(&id),
        specifier: "./gone".to_owned(),
        reason: "Unresolved module: ./gone".to_owned(),
    };
    let module = record.payload().data().source_module.as_str().to_owned();
    Some((reply, id, module, record.evidence_ids))
}

#[test]
fn an_unresolved_import_leaves_the_imports_and_counts_unless_a_gap_names_its_site() {
    let Some((mut reply, id, module, evidence)) = unresolved() else {
        return fail("the golden reply");
    };
    let total = import_records(&mut reply).map_or(0, |records| records.len());
    let found = split(&reply.facts, reply.facts.profile.target_marks(), empty());
    let (imports, unknown) = (found.imports, found.unknown);
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0].id, id);
    assert_eq!(imports.len() + 1, total);
    assert!(imports.iter().all(|import| import.id() != id));
    // A gap of the imports at the same module and evidence names the site.
    let gap = GapFact::resolution("Unresolved module: ./gone", &module);
    let mut record = Record::unknown(FactId::new("UNKNOWN-G"), "gone", None, &module, gap);
    record.evidence_ids = evidence;
    reply.facts.coverage.gaps.push(record.clone());
    assert_eq!(
        split(&reply.facts, reply.facts.profile.target_marks(), empty())
            .unknown
            .len(),
        0
    );
    // A gap at the same module with other evidence names another site.
    record.evidence_ids = vec![EvidenceId::new("EVD-other")];
    reply.facts.coverage.gaps = vec![record];
    assert_eq!(
        split(&reply.facts, reply.facts.profile.target_marks(), empty())
            .unknown
            .len(),
        1
    );
}

#[test]
fn a_macro_body_is_no_import_and_no_unknown() {
    let Some(mut reply) = golden() else {
        return fail("the golden reply");
    };
    let Some(records) = import_records(&mut reply) else {
        return fail("an imports section");
    };
    let total = records.len();
    if let Some(first) = records.first_mut() {
        first.data = ImportFact::MacroBody(first.payload().data().clone());
    }
    let pair = records.first().map(|record| {
        let data = record.payload().data();
        (
            data.source_module.as_str().to_owned(),
            data.target_module.as_str().to_owned(),
        )
    });
    let found = split(&reply.facts, reply.facts.profile.target_marks(), empty());
    assert_eq!((found.imports.len() + 1, found.unknown.len()), (total, 0));
    // The macro body stays as a row of its own, for the fan counts of the modules.
    let bodies: Vec<(String, String)> = found
        .macro_bodies
        .iter()
        .map(|body| {
            (
                body.source_module().to_owned(),
                body.target_module().to_owned(),
            )
        })
        .collect();
    assert_eq!(bodies, pair.into_iter().collect::<Vec<_>>());
}

#[test]
fn the_import_keeps_the_typed_target_and_the_type_check_flag() {
    let Some(mut reply) = golden() else {
        return fail("the golden reply");
    };
    let flags: Vec<bool> = import_records(&mut reply)
        .map(|records| {
            records
                .iter()
                .map(|r| r.payload().data().under_type_checking)
                .collect()
        })
        .unwrap_or_default();
    let ids: Vec<String> = reply
        .facts
        .imports
        .iter()
        .map(|t| t.import_id().as_str().to_owned())
        .collect();
    if let [first, second, ..] = reply.facts.imports.as_mut_slice() {
        *first = Target::External {
            import_id: FactId::new(&ids[0]),
            package: PackageName::new("@x/y"),
        };
        *second = Target::Builtin {
            import_id: FactId::new(&ids[1]),
            name: "fs".to_owned(),
        };
    }
    let imports = split(&reply.facts, reply.facts.profile.target_marks(), empty()).imports;
    let resolved = |id: &str| {
        imports
            .iter()
            .find(|i| i.id() == id)
            .map(|i| i.resolved().clone())
    };
    assert_eq!(
        resolved(&ids[0]),
        Some(Resolved::External("@x/y".to_owned()))
    );
    assert_eq!(resolved(&ids[1]), Some(Resolved::Builtin));
    assert_eq!(resolved(&ids[2]), Some(Resolved::Local));
    let kept: Vec<bool> = imports.iter().map(Import::under_type_checking).collect();
    assert_eq!(kept, flags);
    assert!(flags.contains(&true) && flags.contains(&false));
}

/// Fail the test with a message (clippy refuses `panic!` in this workspace).
fn fail(message: &str) {
    assert_eq!(message, "", "the test setup failed");
}

#[test]
fn an_unresolved_macro_body_counts_as_an_unknown_import() {
    let Some((mut reply, id, _, _)) = unresolved() else {
        return fail("the golden reply");
    };
    let Some(records) = import_records(&mut reply) else {
        return fail("an imports section");
    };
    for record in records.iter_mut().filter(|r| r.fact_id().as_str() == id) {
        record.data = ImportFact::MacroBody(record.payload().data().clone());
    }
    assert_eq!(
        split(&reply.facts, reply.facts.profile.target_marks(), empty())
            .unknown
            .len(),
        1
    );
}

#[test]
fn the_evidence_of_an_import_is_sorted_and_the_gap_site_keeps_the_reply_order() {
    let Some((mut reply, id, module, _)) = unresolved() else {
        return fail("the golden reply");
    };
    let unsorted = vec![EvidenceId::new("EVD-b"), EvidenceId::new("EVD-a")];
    let Some(records) = import_records(&mut reply) else {
        return fail("an imports section");
    };
    for record in records.iter_mut() {
        record.evidence_ids = unsorted.clone();
    }
    let imports = split(&reply.facts, reply.facts.profile.target_marks(), empty()).imports;
    assert!(imports.iter().all(|i| i.evidence() == ["EVD-a", "EVD-b"]));
    // A gap with the sorted evidence names another site than the import with the reply order.
    // A collection gap states no effect, so it names an import only by the same site.
    let mut data = archkeel_facts::data::GapData::at("gone", &module);
    data.resolution_dimension = Some(archkeel_facts::vocab::ResolutionDimension::Imports);
    let gap = GapFact::CollectionGap(data);
    let mut record = Record::unknown(FactId::new("UNKNOWN-G"), "gone", None, &module, gap);
    record.evidence_ids = vec![EvidenceId::new("EVD-a"), EvidenceId::new("EVD-b")];
    reply.facts.coverage.gaps = vec![record.clone()];
    assert_eq!(
        split(&reply.facts, reply.facts.profile.target_marks(), empty())
            .unknown
            .len(),
        1,
        "{id}"
    );
    record.evidence_ids = unsorted;
    reply.facts.coverage.gaps = vec![record];
    assert_eq!(
        split(&reply.facts, reply.facts.profile.target_marks(), empty())
            .unknown
            .len(),
        0
    );
}

#[test]
fn only_two_accepted_profiles_have_typed_target_marks() {
    // The reference engine marks an external and a builtin target for two profiles (AD-372). Each
    // other profile that admission accepts must read its targets by module (AD-450).
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::profile_traits::TargetMarks;
    let Some(golden) = golden() else {
        return fail("the golden reply");
    };
    let accepted: Vec<Profile> = Profile::ALL
        .iter()
        .copied()
        .filter(|profile| {
            let mut reply = golden.clone();
            reply.facts.profile = *profile;
            let text = serde_json::to_string(&reply).unwrap_or_default();
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
            let _ = encoder.write_all(text.as_bytes());
            let bytes = encoder.finish().unwrap_or_default();
            // Linked syntax profiles have no protocol-15 replay representation.
            if serde_json::from_value::<Profile>(serde_json::json!(profile)).is_err() {
                assert!(archkeel_admission::ingest_reply(&bytes, 1 << 30).is_err());
                assert_eq!(profile.target_marks(), TargetMarks::ByModule);
                return false;
            }
            let name = profile.as_str();
            !archkeel_admission::ingest_reply(&bytes, 1 << 30)
                .err()
                .is_some_and(|message| message.contains(&format!("does not check {name} replies")))
        })
        .collect();
    let typed = accepted
        .iter()
        .filter(|profile| profile.target_marks() == TargetMarks::Typed)
        .count();
    assert_eq!(typed, 2, "{accepted:?}");
    // AD-468: admission also checks Dart replies; Python and Dart read targets by module.
    assert_eq!(accepted.len(), 4, "{accepted:?}");
}
