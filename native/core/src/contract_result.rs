// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared contract result, without source observations or verdicts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractResult {
    pub(crate) outcome: Outcome,
    pub(crate) revision: Option<Revision>,
    pub(crate) git_head: Option<String>,
    pub(crate) dirty: Option<bool>,
    pub(crate) issues: Vec<Issue>,
    pub(crate) components: Vec<Component>,
    pub(crate) requires: Vec<Require>,
    pub(crate) layers: Vec<LayerOrder>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Completed,
    Refused,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Revision {
    pub(crate) digest: String,
    pub(crate) files: BTreeMap<String, String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Issue {
    pub(crate) kind: IssueKind,
    pub(crate) path: String,
    pub(crate) component_id: Option<String>,
    pub(crate) message: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IssueKind {
    MissingRoot,
    InvalidNode,
    UnsafePath,
    Unreadable,
    TooManyFiles,
    TooDeep,
    DuplicateId,
    UnknownReference,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Component {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) parent: Option<String>,
    pub(crate) name: String,
    pub(crate) responsibilities: Vec<String>,
    pub(crate) forbidden_responsibilities: Vec<String>,
    pub(crate) layer: Option<String>,
    pub(crate) planned: bool,
    pub(crate) public: Vec<String>,
    pub(crate) scan: Option<ScanSummary>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScanSummary {
    pub(crate) language: String,
    pub(crate) roots: Vec<String>,
    pub(crate) namespace: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Require {
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) rationale: String,
    pub(crate) through: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LayerOrder {
    pub(crate) rule: String,
    pub(crate) layers: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn text() -> String {
        let schema = schemars::schema_for!(ContractResult);
        format!("{}\n", serde_json::to_string_pretty(&schema).unwrap())
    }

    #[test]
    fn committed_schema_matches() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../schema/archkeel-core-contract-1.schema.json");
        assert_eq!(std::fs::read_to_string(path).unwrap_or_default(), text());
    }

    #[test]
    #[ignore = "writes the contract result schema"]
    fn write_contract_schema() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../schema/archkeel-core-contract-1.schema.json");
        std::fs::write(path, text()).unwrap();
    }
}
