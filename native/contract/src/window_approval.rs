// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The approval fields of a site declaration and the digest of their contract content (AD-1810).

use serde_json::Value;

use crate::error::{invalid, Parsed};
use crate::json::{entries, field, Json, Object};
use crate::model::{ContractDigest, DecidedBy, ItemId};
use crate::premises::{DeclaredPremise, PremiseName};
use crate::read::{decided_by, nonempty_field};
use crate::version::{supports, ContractVersion, Feature};

/// The kind of runtime site that a file approval accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteKind {
    /// A script outside the scan roots that can write a global.
    TypescriptOutsideScript,
}

/// One approval for one exact runtime site.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteApproval {
    /// The identity of the decision.
    #[serde(deserialize_with = "site_id")]
    pub id: ItemId,
    /// The exact path of the script outside the scan roots.
    pub path: String,
    /// The kind of the site.
    pub kind: SiteKind,
    /// The premise under which the site is accepted.
    #[serde(deserialize_with = "site_id")]
    pub premise_id: ItemId,
    /// The reason for the decision.
    pub rationale: String,
    /// The author of the decision.
    pub authored_by: DecidedBy,
    /// The role that decided it.
    pub decided_by: DecidedBy,
    /// The person who approved it.
    pub approved_by: String,
    /// The digest of this decision.
    pub entry_digest: String,
}

fn site_id<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<ItemId, D::Error> {
    let value = <String as serde::Deserialize>::deserialize(deserializer)?;
    if value.trim().is_empty() {
        return Err(serde::de::Error::custom(
            "the decision id must not be empty",
        ));
    }
    Ok(crate::macros::Wrap::wrap(value))
}

impl SiteApproval {
    /// An edited decision cannot approve a site.
    pub fn is_approved(&self) -> bool {
        let Ok(mut value) = serde_json::to_value(self) else {
            return false;
        };
        let Some(entry) = value.as_object_mut() else {
            return false;
        };
        entry.remove("entry_digest");
        value.sort_all_objects();
        serde_json::to_vec(&value)
            .is_ok_and(|bytes| ContractDigest::of_bytes(&bytes).as_text() == self.entry_digest)
    }
}

pub(crate) fn read_site(raw: &Json, label: &str, version: ContractVersion) -> Parsed<SiteApproval> {
    if !supports(version, Feature::WindowApproval) {
        return Err(invalid(
            "window_approvals require contract schema_version 3.24.0",
        ));
    }
    let value = value(raw).ok_or_else(|| invalid(format!("{label}: invalid window approval")))?;
    let approval: SiteApproval =
        serde_json::from_value(value).map_err(|why| invalid(format!("{label}: {why}")))?;
    let item = crate::read::object(raw, label)?;
    let _: ItemId = nonempty_field(item, "id", label)?;
    let _: ItemId = nonempty_field(item, "premise_id", label)?;
    if !crate::paths::normal_relative_path(&approval.path)
        || approval.rationale.trim().is_empty()
        || approval.approved_by.trim().is_empty()
        || approval.entry_digest.len() != 64
        || !approval
            .entry_digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid(format!("{label}: invalid window approval fields")));
    }
    Ok(approval)
}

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

#[cfg(test)]
#[test]
fn a_site_approval_does_not_follow_an_edited_path() {
    let mut entry = serde_json::json!({
        "id": "SITE-1",
        "path": "outside/boot.js",
        "kind": "typescript_outside_script",
        "premise_id": "P-SITE",
        "rationale": "The reviewed file has a bounded effect.",
        "authored_by": "agent",
        "decided_by": "agent",
        "approved_by": "lead"
    });
    entry.sort_all_objects();
    let digest = ContractDigest::of_bytes(&serde_json::to_vec(&entry).unwrap());
    entry["entry_digest"] = serde_json::json!(digest.as_text());
    let original: SiteApproval = serde_json::from_value(entry.clone()).unwrap();
    assert!(original.is_approved());
    entry["path"] = serde_json::json!("outside/other.js");
    let changed: SiteApproval = serde_json::from_value(entry).unwrap();
    assert!(!changed.is_approved());
}

#[cfg(test)]
#[test]
fn site_approvals_require_a_unique_path_and_kind() {
    let approval = serde_json::json!({
        "id": "SITE-1",
        "path": "outside/boot.js",
        "kind": "typescript_outside_script",
        "premise_id": "P-SITE",
        "rationale": "The reviewed file has a bounded effect.",
        "authored_by": "agent",
        "decided_by": "agent",
        "approved_by": "lead",
        "entry_digest": "0".repeat(64)
    });
    let mut contract = serde_json::json!({
        "schema_version": "3.26.0", "components": [], "rules": [],
        "declarations": {"window_approvals": [approval.clone()]}
    });
    assert!(crate::contract::parse_file(contract.to_string().as_bytes()).is_ok());
    contract["declarations"]["window_approvals"] = serde_json::json!([approval.clone(), approval]);
    assert!(crate::contract::parse_file(contract.to_string().as_bytes()).is_err());
}
