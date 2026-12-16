// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared contract result, without source observations or verdicts.
//!
//! The nodes retain their typed documents. The other fields are a display projection.
//! Absent and empty `public`, `requires` and `rules` lists have the same display.

use std::collections::BTreeMap;

use archkeel_contract::{DecidedBy, PremiseName, RuleKind};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractResult {
    #[schemars(extend("const" = "archkeel-core-contract-2"))]
    pub(crate) schema_version: &'static str,
    pub(crate) outcome: Outcome,
    pub(crate) contract_schema: Option<&'static str>,
    pub(crate) contract: Option<archkeel_contract::Contract>,
    /// The marker-6 documents as read and validated, keyed by file. The one export of a marker-6 contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) documents: Option<BTreeMap<String, serde_json::Value>>,
    /// What the contract declares and this build cannot check. A verdict must not rest on it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) holds: Vec<HoldRow>,
    pub(crate) revision: Option<Revision>,
    /// The revision of the marker-6 document, for `contract_edit`: the node files and the layout file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) document_revision: Option<String>,
    /// Why the revision is absent for a marker-6 document: the reason that the read gave.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) document_revision_error: Option<String>,
    pub(crate) git_head: Option<String>,
    pub(crate) dirty: Option<bool>,
    pub(crate) issues: Vec<Issue>,
    pub(crate) components: Vec<Component>,
    pub(crate) requires: Vec<Require>,
    pub(crate) layers: Vec<LayerOrder>,
    pub(crate) rules: Vec<RuleSummary>,
    pub(crate) declarations: Option<DeclarationSummary>,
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

#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Issue {
    pub(crate) kind: IssueKind,
    pub(crate) path: String,
    pub(crate) component_id: Option<String>,
    pub(crate) message: String,
}

#[derive(Debug, Serialize, JsonSchema)]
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
    pub(crate) is_planned: bool,
    pub(crate) planned: Option<Vec<String>>,
    #[schemars(with = "Option<String>")]
    pub(crate) decided_by: Option<DecidedBy>,
    pub(crate) public: Vec<String>,
    pub(crate) scan: Option<ScanSummary>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScanSummary {
    pub(crate) language: String,
    pub(crate) roots: Vec<String>,
    pub(crate) namespace: String,
    pub(crate) tsconfig: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Require {
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) rationale: String,
    pub(crate) through: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) granted_operations: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) type_bindings: Vec<String>,
    pub(crate) effective_uses: Vec<archkeel_contract::MemberUse>,
    #[schemars(with = "Option<String>")]
    pub(crate) decided_by: Option<DecidedBy>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LayerOrder {
    pub(crate) rule: String,
    pub(crate) layers: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RuleSummary {
    pub(crate) id: String,
    #[schemars(with = "String")]
    pub(crate) kind: RuleKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) effect: Option<archkeel_contract::RuleEffect>,
    pub(crate) rationale: String,
    #[schemars(with = "String")]
    pub(crate) decided_by: DecidedBy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) components: Option<Vec<String>>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclarationSummary {
    pub(crate) premises: Vec<PremiseSummary>,
    pub(crate) window_patterns: usize,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PremiseSummary {
    pub(crate) id: String,
    #[schemars(with = "String")]
    pub(crate) name: PremiseName,
}

#[cfg(test)]
mod tests {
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
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct HoldRow {
    pub(crate) capability: &'static str,
    pub(crate) field: &'static str,
    pub(crate) component: String,
    pub(crate) item: String,
}
