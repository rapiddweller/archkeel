// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The approval fields of a site declaration and the digest of their contract content (AD-1810).

use serde_json::Value;

use crate::error::{invalid, Parsed};
use crate::json::{entries, field, Json, Object};
use crate::model::{ContractDigest, DecidedBy};
use crate::premises::{DeclaredPremise, PremiseName};
use crate::read::{decided_by, nonempty_field};
use crate::version::{supports, ContractVersion, Feature};

record!(
    pub(crate),
    /// The optional approval fields of a runtime site declaration.
    WindowApproval {
        /// The role of the author.
        #[serde(skip_serializing_if = "Option::is_none")]
        authored_by: Option<DecidedBy>,
        /// The role that made the decision.
        #[serde(skip_serializing_if = "Option::is_none")]
        decided_by: Option<DecidedBy>,
        /// The person or agent role that approved the decision.
        #[serde(skip_serializing_if = "Option::is_none")]
        approved_by: Option<String>,
        /// The ID of the premise that this decision uses.
        #[serde(skip_serializing_if = "Option::is_none")]
        premise_id: Option<String>,
        /// The repository-relative site path.
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// The recorded digest of the approved content.
        #[serde(skip_serializing_if = "Option::is_none")]
        entry_digest: Option<String>,
        /// Whether the recorded digest matches the entry and its referenced premise.
        #[serde(skip)]
        digest_matches: Option<bool>,
    }
);

pub(crate) const FIELDS: [&str; 6] = [
    "authored_by",
    "decided_by",
    "approved_by",
    "premise_id",
    "path",
    "entry_digest",
];

pub(crate) fn read(
    item: &Object,
    label: &str,
    version: ContractVersion,
    premises: &[DeclaredPremise],
) -> Parsed<WindowApproval> {
    if !supports(version, Feature::WindowApproval)
        && FIELDS.iter().any(|key| field(item, key).is_some())
    {
        return Err(invalid(format!(
            "{label}: window approvals require contract schema_version 3.24.0"
        )));
    }
    let role = |key: &str| {
        field(item, key)
            .map(|value| decided_by(value, &format!("{label}.{key}")))
            .transpose()
    };
    let text = |key: &str| {
        field(item, key)
            .map(|_| nonempty_field::<String>(item, key, label))
            .transpose()
    };
    let path = text("path")?;
    if path
        .as_deref()
        .is_some_and(|value| !crate::paths::normal_relative_path(value))
    {
        return Err(invalid(format!(
            "{label}.path must be a repository-relative path"
        )));
    }
    let premise_id = text("premise_id")?;
    let entry_digest = text("entry_digest")?;
    let premise = premises.iter().find(|premise| {
        premise.name == PremiseName::UserCodeOutsideProduct
            && Some(premise.id.as_text()) == premise_id.as_deref()
    });
    let digest_matches = entry_digest.as_deref().map(|recorded| {
        premise
            .and_then(|premise| digest(item, premise))
            .is_some_and(|expected| expected.as_text() == recorded)
    });
    Ok(WindowApproval {
        authored_by: role("authored_by")?,
        decided_by: role("decided_by")?,
        approved_by: text("approved_by")?,
        premise_id,
        path,
        entry_digest,
        digest_matches,
    })
}

fn digest(item: &Object, premise: &DeclaredPremise) -> Option<ContractDigest> {
    let entry = entries(item)
        .filter(|(key, _)| *key != "entry_digest")
        .map(|(key, raw)| Some((key.to_owned(), value(raw)?)))
        .collect::<Option<serde_json::Map<_, _>>>()?;
    let mut bytes = serde_json::json!({"entry": entry, "premise": premise});
    bytes.sort_all_objects();
    Some(ContractDigest::of_bytes(&serde_json::to_vec(&bytes).ok()?))
}

pub(crate) fn value(raw: &Json) -> Option<Value> {
    Some(match raw {
        Json::Null => Value::Null,
        Json::Bool(value) => Value::Bool(*value),
        Json::Int(value) => i64::try_from(*value)
            .map(Value::from)
            .or_else(|_| u64::try_from(*value).map(Value::from))
            .ok()?,
        Json::Float => return None,
        Json::Text(value) => Value::String(value.clone()),
        Json::Array(items) => Value::Array(items.iter().map(value).collect::<Option<_>>()?),
        Json::Object(item) => Value::Object(
            entries(item)
                .map(|(key, raw)| Some((key.to_owned(), value(raw)?)))
                .collect::<Option<_>>()?,
        ),
    })
}
