// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read `pubspec.yaml` metadata (package name) via `saphyr` (YAML 1.2).

use saphyr::{LoadableYamlNode, Yaml};

use crate::module::is_identifier;

/// The metadata of one `pubspec.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pubspec {
    /// The package name, when a valid YAML mapping declares one valid Dart identifier `name`.
    pub(crate) name: Option<String>,
}

/// Parse one YAML document with `saphyr` (duplicate mapping keys are rejected by default).
/// Returns `Ok(None)` for an empty or comment-only document, and `Err` for invalid or
/// multi-document YAML.
pub(crate) fn parse_yaml(text: &str) -> Result<Option<Yaml<'static>>, String> {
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

/// Decode the bytes of `pubspec.yaml` via `saphyr`. Non-UTF-8 or malformed YAML gives no name.
pub(crate) fn read(raw: &[u8]) -> Pubspec {
    let Ok(text) = std::str::from_utf8(raw) else {
        return Pubspec { name: None };
    };
    let Ok(Some(doc)) = parse_yaml(text) else {
        return Pubspec { name: None };
    };
    Pubspec {
        name: extract_name(&doc),
    }
}

fn extract_name(doc: &Yaml<'_>) -> Option<String> {
    let name = doc.as_mapping_get("name").and_then(Yaml::as_str)?;
    is_identifier(name).then(|| name.to_owned())
}

#[cfg(test)]
#[path = "../tests/unit/pubspec_tests.rs"]
mod tests;
