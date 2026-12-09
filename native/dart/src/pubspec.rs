// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read `pubspec.yaml` metadata (package name and SDK constraint) via `saphyr` (YAML 1.2).

use saphyr::{LoadableYamlNode, Yaml};

use crate::module::is_identifier;

/// The state of the SDK requirement, as `RuntimeRequirementState` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SdkState {
    Declared,
    #[serde(rename = "requirement_missing")]
    Missing,
    #[serde(rename = "requirement_invalid")]
    Invalid,
}

impl SdkState {
    #[cfg(feature = "dump")]
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            SdkState::Declared => "declared",
            SdkState::Missing => "requirement_missing",
            SdkState::Invalid => "requirement_invalid",
        }
    }
}

/// The metadata of one `pubspec.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pubspec {
    /// The package name, when a valid YAML mapping declares one valid Dart identifier `name`.
    pub(crate) name: Option<String>,
    pub(crate) sdk: Option<String>,
    pub(crate) state: SdkState,
}

/// Parse one YAML document with `saphyr` (duplicate mapping keys are rejected by default).
/// Returns `Ok(None)` for an empty or comment-only document, and `Err` for invalid or
/// multi-document YAML.
pub(crate) fn parse_yaml(text: &str) -> Result<Option<Yaml<'_>>, String> {
    let mut documents = Yaml::load_from_str(text).map_err(|error| error.to_string())?;
    match documents.len() {
        0 => Ok(None),
        1 => Ok(documents.pop()),
        _ => Err("pubspec.yaml contains multiple YAML documents".to_owned()),
    }
}

/// Extract the validated Dart package `name` from a `pubspec.yaml` document using `saphyr`.
/// Returns `Ok(None)` when the document declares no valid Dart identifier `name`, and `Err` when
/// the YAML is malformed or contains duplicate keys.
pub fn package_name(yaml: &str) -> Result<Option<String>, String> {
    let Some(doc) = parse_yaml(yaml)? else {
        return Ok(None);
    };
    Ok(extract_name(&doc))
}

/// Decode the bytes of `pubspec.yaml` via `saphyr`. Non-UTF-8 or malformed YAML gives an invalid
/// requirement.
pub(crate) fn read(raw: &[u8]) -> Pubspec {
    let Ok(text) = std::str::from_utf8(raw) else {
        return Pubspec {
            name: None,
            sdk: None,
            state: SdkState::Invalid,
        };
    };
    let doc = match parse_yaml(text) {
        Ok(Some(doc)) => doc,
        Ok(None) => {
            return Pubspec {
                name: None,
                sdk: None,
                state: SdkState::Missing,
            };
        }
        Err(_) => {
            return Pubspec {
                name: None,
                sdk: None,
                state: SdkState::Invalid,
            };
        }
    };
    let name = extract_name(&doc);
    let (sdk, state) = extract_sdk(&doc);
    Pubspec { name, sdk, state }
}

fn extract_name(doc: &Yaml<'_>) -> Option<String> {
    let name = doc.as_mapping_get("name").and_then(Yaml::as_str)?;
    is_identifier(name).then(|| name.to_owned())
}

fn extract_sdk(doc: &Yaml<'_>) -> (Option<String>, SdkState) {
    let Some(environment) = doc.as_mapping_get("environment") else {
        return (None, SdkState::Missing);
    };
    if environment.is_null() {
        return (None, SdkState::Missing);
    }
    let Some(env_map) = environment.as_mapping() else {
        return (None, SdkState::Invalid);
    };
    let Some(sdk_node) = env_map.get(&Yaml::value_from_str("sdk")) else {
        return (None, SdkState::Missing);
    };
    let Some(sdk) = sdk_node.as_str() else {
        return (None, SdkState::Invalid);
    };
    let trimmed = sdk.trim();
    if trimmed.is_empty() {
        return (None, SdkState::Invalid);
    }
    (Some(trimmed.to_owned()), SdkState::Declared)
}

#[cfg(test)]
#[path = "pubspec_tests.rs"]
mod tests;
