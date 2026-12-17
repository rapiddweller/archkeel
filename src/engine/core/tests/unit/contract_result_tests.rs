// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use std::path::Path;

fn text() -> String {
    let schema = schemars::generate::SchemaSettings::default()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<ContractResult>();
    format!("{}\n", serde_json::to_string_pretty(&schema).unwrap())
}

#[test]
fn committed_schema_matches_contract_projection() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../schema/archkeel-core-contract-2.schema.json");
    assert_eq!(std::fs::read_to_string(path).unwrap_or_default(), text());
}

#[test]
#[ignore = "writes the contract result schema"]
fn write_contract_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../schema/archkeel-core-contract-2.schema.json");
    std::fs::write(path, text()).unwrap();
}
