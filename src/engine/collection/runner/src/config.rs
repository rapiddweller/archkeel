// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Scan configuration types, TOML shape and shared field checks (AD-406).

use archkeel_facts::envelope::Profile;
use toml::{Table, Value};

/// The root node of the contract tree. A scan that verifies reads the tree from the repository root; the
/// contract crate names the same file (`NODE_FILE`, held equal by a test of the core).
pub(crate) const CONTRACT_FILE: &str = ".archkeel.json";
/// The characters that `_path` refuses: NUL, backslash, colon and the glob tokens.
const UNSAFE: [char; 10] = ['\0', '\\', ':', '*', '?', '[', ']', '{', '}', '!'];
/// `threading.TIMEOUT_MAX` on the 64-bit platforms of the wheel.
const TIMEOUT_MAX: i64 = 9_223_372_036;
/// `facts_codec.MAX_RESPONSE_LIMIT_BYTES`.
const MAX_RESPONSE_LIMIT_BYTES: i64 = 1 << 32;

/// Why the configuration gives no collection request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The Python parser refuses it too.
    Invalid(String),
    /// Valid, but the in-process path does not run it yet: the part and why.
    Unsupported(&'static str, String),
}

impl Refused {
    /// The refusal that the caller reports for this configuration.
    pub(crate) fn refusal(self) -> crate::refusal::Refusal {
        match self {
            Self::Invalid(why) => crate::refusal::refused("config", why),
            Self::Unsupported(part, why) => crate::refusal::refused(part, why),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Rejected {
    pub(crate) reason: Refused,
    pub(crate) contract: Option<String>,
}

impl From<Refused> for Rejected {
    fn from(reason: Refused) -> Self {
        Self {
            reason,
            contract: None,
        }
    }
}

/// The settings of a linked scan, as `ScanConfig` holds them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub profile: Profile,
    pub roots: Vec<String>,
    pub namespace: String,
    pub contract: Option<String>,
    pub tsconfig: String,
    pub bundler: bool,
    pub assembly_manifest: Option<String>,
    pub assembly_page: Option<String>,
    pub exclude_test_sources: bool,
    pub python: Option<String>,
    pub import_roots_ambiguous: bool,
    pub typescript_declarations: bool,
}

pub(crate) fn invalid(text: &str) -> Refused {
    Refused::Invalid(text.to_owned())
}

/// Parse TOML bytes into the raw `[scan]` table and whether `[scan]` is the sole top-level table.
pub(crate) fn parse_raw_scan(payload: &[u8], name: &str) -> Result<(Table, bool), Rejected> {
    let text = std::str::from_utf8(payload)
        .map_err(|error| Refused::Invalid(format!("invalid {name}: {error}")))?;
    if text.trim_start().starts_with('{') {
        return Err(invalid(&format!(
            "RETIRED FORMAT: {name} is a JSON system document, which was removed in 5.0; the system is the contract \
             tree and each part has its own `archkeel.toml`. 5.0 uses a new contract format and refuses a \
             4.x document. Write the configuration as TOML by hand. {}",
            crate::migration::MIGRATION_HINT
        ))
        .into());
    }
    let mut raw = text
        .parse::<Table>()
        .map_err(|error| Refused::Invalid(format!("invalid {name}: {error}")))?;
    let only_scan = raw.len() == 1;
    let Some(Value::Table(scan)) = raw.remove("scan") else {
        return Err(invalid("configuration must contain only [scan]").into());
    };
    Ok((scan, only_scan))
}

/// A Boolean field: absent is false, and a value that is not a Boolean is refused.
pub(crate) fn flag(scan: &Table, key: &str, message: &str) -> Result<bool, Refused> {
    match scan.get(key) {
        None => Ok(false),
        Some(Value::Boolean(value)) => Ok(*value),
        Some(_) => Err(invalid(message)),
    }
}

/// `_collector_settings` and `_collector_timeout`: the limits of a subprocess collector. They do
/// not change the request, so the core only checks them as the Python parser does.
pub(crate) fn collector_limits(scan: &Table) -> Result<(), Refused> {
    if let Some(value) = scan.get("collector_output_limit_bytes") {
        match value {
            Value::Integer(limit) if (1..=MAX_RESPONSE_LIMIT_BYTES).contains(limit) => {}
            _ => {
                return Err(Refused::Invalid(format!(
                    "scan.collector_output_limit_bytes must be a positive integer no greater \
                     than {MAX_RESPONSE_LIMIT_BYTES} bytes"
                )))
            }
        }
    }
    if let Some(value) = scan.get("collector_timeout_seconds") {
        match value {
            Value::Integer(seconds) if (1..=TIMEOUT_MAX).contains(seconds) => {}
            _ => {
                return Err(Refused::Invalid(format!(
                    "scan.collector_timeout_seconds must be a positive integer no larger than \
                     {TIMEOUT_MAX}"
                )))
            }
        }
    }
    Ok(())
}

/// `_source_scope`: the roots, in their canonical POSIX form, without a repeat or an overlap.
pub(crate) fn roots(scan: &Table) -> Result<Vec<String>, Refused> {
    let items = match scan.get("roots") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => return Err(invalid("scan.roots must be a non-empty list")),
    };
    let mut roots: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        roots.push(posix(&safe_path(item, "scan.roots item", true)?));
    }
    for (at, current) in roots.iter().enumerate() {
        for other in roots.iter().skip(at.saturating_add(1)) {
            if current == other {
                return Err(invalid("scan.roots must not contain duplicates"));
            }
            if is_parent(current, other) || is_parent(other, current) {
                return Err(invalid("scan.roots must not overlap"));
            }
        }
    }
    Ok(roots)
}

/// `PurePosixPath(parent) in PurePosixPath(child).parents` for two canonical relative paths.
fn is_parent(parent: &str, child: &str) -> bool {
    parent == "." && child != "."
        || child
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `_NAMESPACE`: an ASCII dotted namespace.
pub(crate) fn namespace(scan: &Table, allow_empty: bool) -> Result<String, Refused> {
    let message = "scan.namespace must be an ASCII dotted namespace";
    let Some(Value::String(text)) = scan.get("namespace") else {
        return Err(invalid(message));
    };
    let part = |part: &str| {
        let mut characters = part.chars();
        characters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && characters.all(|next| next.is_ascii_alphanumeric() || next == '_')
    };
    if (allow_empty && text.is_empty()) || text.split('.').all(part) {
        Ok(text.clone())
    } else {
        Err(invalid(message))
    }
}

/// `_path`: a non-empty safe POSIX relative path. `allow_dot` admits `.`.
/// `scan.root` names a folder that holds this file: `.` or one or more `..` parts (AD-776). The
/// shell chooses the root from it; the core only checks its form.
pub(crate) fn stated_root(scan: &Table) -> Result<(), Refused> {
    match scan.get("root") {
        None => Ok(()),
        Some(Value::String(text)) if text == "." || text.split('/').all(|part| part == "..") => {
            Ok(())
        }
        Some(_) => Err(invalid(
            "scan.root must be \".\" or a path of \"..\" parts, such as \"../..\"",
        )),
    }
}

pub(crate) fn safe_path(value: &Value, field: &str, allow_dot: bool) -> Result<String, Refused> {
    let text = match value {
        Value::String(text) if !text.is_empty() => text,
        _ => {
            return Err(Refused::Invalid(format!(
                "{field} must be a non-empty string"
            )))
        }
    };
    let unsafe_text = text.contains(UNSAFE)
        || text.starts_with('/')
        || text.split('/').any(|part| part == "..")
        || (!allow_dot && text == ".");
    if unsafe_text {
        return Err(Refused::Invalid(format!(
            "{field} must be a safe POSIX relative path"
        )));
    }
    Ok(text.clone())
}

/// `PurePosixPath(value).as_posix()` of a relative path: no empty part, no `.` part, and `.`
/// for a path that has no other part.
pub(crate) fn posix(value: &str) -> String {
    let parts: Vec<&str> = value
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

#[cfg(test)]
#[path = "../tests/unit/config_tests.rs"]
mod tests;
