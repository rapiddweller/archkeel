// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{present, Name, Operation, Seq, Slug};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "if" = serde_json::json!({"properties": {"operations": {"maxItems": 0}}}),
    "then" = serde_json::json!({
        "required": ["uses"],
        "properties": {"uses": {"contains": {"anyOf": [
            {"required":["projection"]},
            {"required":["members"],"properties":{"members":{"minItems":1}}}
        ]}}}
    })
))]
pub(crate) struct Interface {
    pub(crate) id: Slug,
    /// An empty list requires at least one member grant in `uses`.
    pub(crate) operations: Seq<Operation, 0, false>,
    /// Explicit member grants on types of this component. Only a whole-interface selector grants them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<Use, 1, false>")]
    pub(crate) uses: Option<Seq<Use, 1, false>>,
}

/// A projection grants public fields. Named members on it grant only declared methods.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "if" = serde_json::json!({"not":{"required":["projection"]}}),
    "then" = serde_json::json!({"required":["members"]})
))]
pub(crate) struct Use {
    #[serde(rename = "type")]
    pub(crate) ty: Name,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<Name, 0, true>")]
    pub(crate) members: Option<Seq<Name, 0, true>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "bool", extend("const" = true))]
    pub(crate) projection: Option<bool>,
}

impl Use {
    pub(crate) fn members(&self) -> &[Name] {
        self.members.as_ref().map_or(&[], |list| &list.0)
    }
}
