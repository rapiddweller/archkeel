// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `package.json` files as the resolver reads them, and the `exports` field of a package.
//!
//! Each read goes through the snapshot, so each manifest becomes a digested input.

use serde_json::{Map, Value};

use archkeel_snapshot::paths::join;
use archkeel_snapshot::Snapshot;

/// A value that the resolver does not observe, with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unknown {
    pub reason: String,
    /// The reason concerns package metadata inside a dependency, which a bundler decides itself.
    pub package_internal: bool,
}

impl Unknown {
    pub(crate) fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            package_internal: false,
        }
    }

    pub(crate) fn internal(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            package_internal: true,
        }
    }
}

/// A lookup result: a hit, a reason it is not known, or no hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Lookup<T> {
    Hit(T),
    Unknown(Unknown),
    Missing,
}

impl<T> Lookup<T> {
    /// `Some` for a hit or an unknown; the search stops there.
    pub(crate) fn stops(self) -> Option<Lookup<T>> {
        match self {
            Lookup::Missing => None,
            other => Some(other),
        }
    }
}

pub(crate) type Json = Map<String, Value>;

/// `config.decode`: the text of a JSON file without its byte order marks.
pub(crate) fn decode(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .trim_start_matches('\u{feff}')
        .to_owned()
}

/// `Resolver._manifest`: the `package.json` of a directory.
pub(crate) fn read(snapshot: &mut Snapshot, directory: &str) -> (Option<String>, Lookup<Json>) {
    let path = join(directory, "package.json");
    let Some(raw) = snapshot.read(&path) else {
        return (None, Lookup::Missing);
    };
    let found = match serde_json::from_str::<Value>(&decode(&raw)) {
        Ok(Value::Object(map)) => Lookup::Hit(map),
        Ok(_) => Lookup::Unknown(Unknown::new(format!(
            "Package metadata is not an object: {path}"
        ))),
        Err(_) => Lookup::Unknown(Unknown::new(format!(
            "Package metadata is not valid JSON: {path}"
        ))),
    };
    (Some(path), found)
}

/// Whether `exports` is truthy in JavaScript, where an empty object still counts.
pub(crate) fn declares_exports(manifest: &Json) -> bool {
    match manifest.get("exports") {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(_) => true,
    }
}

/// `_package_type`: whether the manifest says `"type": "module"`.
pub(crate) fn is_module(manifest: &Json) -> bool {
    manifest.get("type").and_then(Value::as_str) == Some("module")
}

/// What `exports` selects for a condition set: a path, a reason, or nothing.
pub(crate) enum Condition {
    Target(String),
    Unknown(Unknown),
    Nothing,
}

/// `Resolver._export_condition`: the first target that an active condition names.
pub(crate) fn condition(value: &Value, esm: bool, node_runtime: bool) -> Condition {
    let object = match value {
        Value::String(text) => return Condition::Target(text.clone()),
        Value::Object(object) => object,
        _ => {
            return Condition::Unknown(Unknown::new("Package exports conditions are not observed"))
        }
    };
    let active = if esm { "import" } else { "require" };
    for (name, target) in object {
        match name.as_str() {
            "types" if node_runtime => continue,
            "types" | "default" => {}
            name if name == active => {}
            "node" if node_runtime => {}
            "import" | "require" => continue,
            other => {
                return Condition::Unknown(Unknown::internal(format!(
                    "Package exports condition is not observed: {other}"
                )))
            }
        }
        if !(target.is_object() || target.is_string()) {
            return Condition::Unknown(Unknown::new("Package exports conditions are not observed"));
        }
        match condition(target, esm, node_runtime) {
            Condition::Nothing => {}
            selected => return selected,
        }
    }
    Condition::Nothing
}

/// A literal entry has no capture. Only a single matching directory pattern
/// can supply a capture, and only after the exact key (including null) is checked.
pub(crate) struct Export<'a> {
    pub value: &'a Value,
    capture: Option<&'a str>,
}

impl Export<'_> {
    pub(crate) fn target(&self, target: String) -> Result<String, Unknown> {
        let Some(capture) = self.capture else {
            return Ok(target);
        };
        let Some((prefix, suffix)) = target.split_once('*') else {
            return Err(Unknown::new(
                "Package export pattern needs a single substitution",
            ));
        };
        if suffix.contains('*') {
            return Err(Unknown::new(
                "Repeated package export substitution is not observed",
            ));
        }
        Ok(format!("{prefix}{capture}{suffix}"))
    }
}

fn pattern<'a>(map: &'a Json, key: &'a str) -> Option<Export<'a>> {
    if !plain_target(key) || key.contains('*') {
        return None;
    }
    let mut found = None;
    for (path, value) in map.iter().filter(|(path, _)| path.contains('*')) {
        let prefix = path.strip_suffix('*')?;
        if !prefix.ends_with('/') || prefix.contains('*') {
            return None;
        }
        let Some(capture) = key.strip_prefix(prefix) else {
            continue;
        };
        if found.is_some() || capture.contains('/') {
            return None;
        }
        found = Some(Export {
            value,
            capture: Some(capture),
        });
    }
    found
}

/// The `exports` entry for `key`, or why none can be chosen.
pub(crate) fn selected<'a>(
    exports: &'a Value,
    name: &str,
    rest: &str,
    key: &'a str,
) -> Result<Option<Export<'a>>, Unknown> {
    let literal = |value| Export {
        value,
        capture: None,
    };
    match exports {
        Value::String(_) => Ok(rest.is_empty().then(|| literal(exports))),
        Value::Object(map) => {
            let dotted = map.keys().filter(|key| key.starts_with('.')).count();
            if dotted == 0 {
                return Ok(rest.is_empty().then(|| literal(exports)));
            }
            if dotted != map.len() {
                return Err(Unknown::new(format!(
                    "Package exports map shape is not observed: {name}"
                )));
            }
            let found = map.get(key);
            if let Some(value) = found.filter(|value| !value.is_null()) {
                return Ok(Some(literal(value)));
            }
            if rest.is_empty() || !map.keys().any(|item| item.contains('*')) {
                return Ok(None);
            }
            if found.is_none() {
                if let Some(entry) = pattern(map, key) {
                    return Ok(Some(entry));
                }
            }
            Err(Unknown::new(format!(
                "Package exports patterns are not observed: {name}/{rest}"
            )))
        }
        _ => Err(Unknown::new(format!(
            "Package exports shape is not observed: {name}"
        ))),
    }
}

/// `\./[^/%?#\\]+(?:/[^/%?#\\]+)*\Z` without a `.`, `..` or `node_modules` segment.
pub(crate) fn plain_target(target: &str) -> bool {
    let Some(rest) = target.strip_prefix("./") else {
        return false;
    };
    rest.split('/').all(|segment| {
        !segment.is_empty()
            && !segment.contains(['%', '?', '#', '\\'])
            && !matches!(segment, "." | "..")
            && !segment.eq_ignore_ascii_case("node_modules")
    })
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
