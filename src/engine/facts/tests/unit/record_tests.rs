// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The protocol 9 wire of one import record, byte for byte, its read-set and the decode errors.

use crate::data::ImportData;
use crate::ids::{EvidenceId, FactId, ModuleName, PackageName};
use crate::nullable::Nullable;
use crate::vocab::{Area, EvidenceClass, RouteWithheld};
use crate::{ImportFact, Record, Section};
use serde_json::Value;

/// The import record as the native TypeScript collector writes it before this crate (`imports.rs`).
const WIRE: &str = concat!(
    r#"{"id":"IMP-0123456789abcdef","evidence_class":"FACT","area":"source","kind":"import","#,
    r#""title":"app.a_x2e_ts imports ./b","subjects":["app.a_x2e_ts","app.b_x2e_ts"],"#,
    r#""evidence_ids":["EVD-0123456789abcdef"],"rule_ids":[],"fact_ids":[],"provenance":[],"#,
    r#""data":{"source_module":"app.a_x2e_ts","source_package":"app","#,
    r#""target_module":"app.b_x2e_ts","target_package":"app","symbol":null,"binding":null,"#,
    r#""symbols_known":false,"specifier":"./b","type_only":false,"relative_level":0,"#,
    r#""under_type_checking":false,"reexport":false,"module_level_import":true}}"#
);

fn import() -> Record<ImportFact> {
    Record {
        id: FactId::new("IMP-0123456789abcdef"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: "app.a_x2e_ts imports ./b".to_owned(),
        subjects: vec!["app.a_x2e_ts".to_owned(), "app.b_x2e_ts".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-0123456789abcdef")],
        fact_ids: Vec::new(),
        data: ImportFact::Import(ImportData {
            source_module: ModuleName::new("app.a_x2e_ts"),
            source_package: PackageName::new("app"),
            target_module: ModuleName::new("app.b_x2e_ts"),
            target_package: PackageName::new("app"),
            symbol: None,
            binding: None,
            symbols_known: false,
            specifier: Some("./b".to_owned()),
            type_only: Some(false),
            relative_level: 0,
            under_type_checking: false,
            reexport: false,
            module_level_import: true,
            ..ImportData::statement()
        }),
    }
}

#[test]
fn only_a_linked_collector_can_withhold_a_route() {
    let mut live = import();
    for cause in [
        RouteWithheld::UnreadableExportList,
        RouteWithheld::ModuleBindingsAccess,
        RouteWithheld::TypeOnlyReexport,
    ] {
        live.data.data_mut().route_withheld = Some(cause);
        assert_eq!(serde_json::to_string(&live).unwrap(), WIRE);
        let mut replay: Value = serde_json::from_str(WIRE).unwrap();
        replay["data"]["route_withheld"] = cause.as_str().into();
        assert!(serde_json::from_value::<Record<ImportFact>>(replay).is_err());
    }
}

#[test]
fn the_wire_of_an_import_is_byte_equal_to_the_native_reply() {
    let mut live = import();
    live.data.data_mut().binding_operation = Some(true);
    assert_eq!(serde_json::to_string(&live).unwrap(), WIRE);
    assert!(serde_json::from_str::<Record<ImportFact>>(&WIRE.replace(
        "\"relative_level\":0",
        "\"relative_level\":0,\"binding_operation\":false"
    ))
    .is_err());
    assert_eq!(
        serde_json::to_string(&import()).expect("JSON"),
        WIRE.to_owned()
    );
    let back: Record<ImportFact> = serde_json::from_str(WIRE).expect("an import record");
    assert_eq!(back, import());
}

fn with(key: &str, value: Value) -> String {
    let mut record: Value = serde_json::from_str(WIRE).expect("JSON");
    record[key] = value;
    record.to_string()
}

#[test]
fn a_record_outside_the_protocol_is_a_decode_error() {
    let cases = [
        with("kind", "symbol".into()),
        with("area", "Source".into()),
        with("rule_ids", serde_json::json!(["RULE-1"])),
        with("provenance", serde_json::json!(["x"])),
        with("extra", true.into()),
        with("data", serde_json::json!({"source_module": "a"})),
        WIRE.replace("\"relative_level\":0", "\"relative_level\":0,\"line\":1"),
        // A field that the wire always writes, also as `null`, must be present.
        WIRE.replace("\"symbol\":null,", ""),
    ];
    for case in cases {
        assert!(
            serde_json::from_str::<Record<ImportFact>>(&case).is_err(),
            "decoded: {case}"
        );
    }
}

#[test]
fn a_kind_of_another_section_is_a_decode_error() {
    let section = format!(r#"{{"name":"calls","records":[{WIRE}]}}"#);
    assert!(serde_json::from_str::<Section>(&section).is_err());
    let section = format!(r#"{{"name":"imports","records":[{WIRE}]}}"#);
    assert!(serde_json::from_str::<Section>(&section).is_ok());
}

#[test]
fn a_null_and_an_absent_field_stay_different() {
    let mut data = ImportData::statement();
    data.script_member = Nullable::Null;
    let text = serde_json::to_string(&data).expect("JSON");
    assert!(text.contains("\"script_member\":null"));
    data.script_member = Nullable::Absent;
    let text = serde_json::to_string(&data).expect("JSON");
    assert!(!text.contains("script_member"));
}

#[test]
fn omitted_null_and_value_fields_keep_their_exact_wire_bytes() {
    let cases = [
        (Nullable::Absent, Some("./b"), WIRE.to_owned()),
        (
            Nullable::Null,
            Some("./b"),
            WIRE.replace(
                r#""module_level_import":true"#,
                r#""module_level_import":true,"script_member":null"#,
            ),
        ),
        (
            Nullable::Value("member".to_owned()),
            Some("./b"),
            WIRE.replace(
                r#""module_level_import":true"#,
                r#""module_level_import":true,"script_member":"member""#,
            ),
        ),
        (
            Nullable::Absent,
            None,
            WIRE.replace(r#""specifier":"./b","#, ""),
        ),
    ];
    for (member, specifier, expected) in cases {
        let mut record = import();
        assert!(matches!(record.data, ImportFact::Import(_)));
        if let ImportFact::Import(data) = &mut record.data {
            data.script_member = member;
            data.specifier = specifier.map(str::to_owned);
        }
        assert_eq!(serde_json::to_string(&record).expect("JSON"), expected);
        assert_eq!(
            serde_json::from_str::<Record<ImportFact>>(&expected).expect("decode"),
            record
        );
    }
}
