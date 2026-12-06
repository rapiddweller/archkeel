// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the string table in a Rust compiler analysis receipt.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Component, Path};

pub(super) fn source_digests(build: &Value, root: &Path) -> Option<BTreeMap<String, String>> {
    let files = build.get("files")?.as_array()?;
    if files.is_empty() {
        return None;
    }
    let mut digests = BTreeMap::new();
    for file in files {
        let [path, _] = file.as_array()?.as_slice() else {
            return None;
        };
        let path = path.as_str()?;
        if !Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        let bytes = std::fs::read(root.join(path)).ok()?;
        digests.insert(
            path.to_owned(),
            archkeel_facts::identity::sha256_hex(&bytes),
        );
    }
    Some(digests)
}

pub(super) fn sources_match(build: &Value, root: &Path) -> bool {
    let Some(current) = source_digests(build, root) else {
        return false;
    };
    build["files"].as_array().is_some_and(|files| {
        files.iter().all(|file| {
            let Some([path, digest]) = file.as_array().map(Vec::as_slice) else {
                return false;
            };
            path.as_str()
                .zip(digest.as_str())
                .is_some_and(|(path, digest)| {
                    current.get(path).is_some_and(|value| value == digest)
                })
        })
    })
}

pub(super) struct ReceiptIdentity<'a> {
    pub(super) rustc: &'a str,
    pub(super) target: &'a str,
    pub(super) driver: &'a str,
    pub(super) lock: &'a str,
}

pub(super) fn check_header(
    build: &Value,
    (unit, config): (&str, &str),
    identity: ReceiptIdentity<'_>,
    inputs: &BTreeMap<&str, &str>,
) -> Option<Vec<(String, String)>> {
    if build.get("k")?.as_str()? != "build"
        || build.get("schema")?.as_u64()? != 1
        || build.get("unit")?.as_str()? != unit
        || build.get("test")?.as_bool()?
        || build.get("cfg")?.as_str()? != config
    {
        return None;
    }
    for (key, expected) in [
        ("rustc", identity.rustc),
        ("target_triple", identity.target),
        ("driver_sha256", identity.driver),
        ("cargo_lock_sha256", identity.lock),
    ] {
        if build.get(key)?.as_str()?.trim() != expected.trim() {
            return None;
        }
    }
    build
        .get("files")?
        .as_array()?
        .iter()
        .map(|file| {
            let [path, digest] = file.as_array()?.as_slice() else {
                return None;
            };
            let (path, digest) = (path.as_str()?, digest.as_str()?);
            if inputs.get(path).is_some_and(|observed| *observed != digest) {
                return None;
            }
            Some((path.to_owned(), digest.to_owned()))
        })
        .collect()
}

pub(super) fn load(text: &str) -> Option<(Value, Vec<Value>, bool)> {
    let lines: Vec<&str> = text.lines().collect();
    let end: Value = serde_json::from_str(lines.last()?).ok()?;
    let table: Value = serde_json::from_str(lines.get(1)?).ok()?;
    if end.get("k")?.as_str()? != "end" || end.get("lines")?.as_u64()? + 1 != lines.len() as u64 {
        return None;
    }
    let names = table.get("v")?.as_array()?;
    let mut records = Vec::new();
    let mut complete = true;
    for line in lines.get(2..lines.len() - 1)? {
        let record = serde_json::from_str(line)
            .ok()
            .and_then(|mut record: Value| {
                if record.get("k")?.as_str()? == "indirect_call" {
                    resolve_call_names(&mut record, names)?;
                }
                Some(record)
            });
        if let Some(record) = record {
            records.push(record);
        } else {
            complete = false;
        }
    }
    Some((
        serde_json::from_str(lines.first()?).ok()?,
        records,
        complete,
    ))
}

fn resolve_call_names(record: &mut Value, names: &[Value]) -> Option<()> {
    let lookup = |value: &Value| names.get(usize::try_from(value.as_u64()?).ok()?).cloned();
    for key in ["module", "owner_file", "file", "kind"] {
        record[key] = lookup(record.get(key)?)?;
    }
    for key in ["item", "expression", "receiver", "method", "signature"] {
        if let Some(value) = record.get(key).filter(|value| !value.is_null()) {
            record[key] = lookup(value)?;
        }
    }
    if let Some(arguments) = record.get_mut("callbacks") {
        for argument in arguments.as_array_mut()? {
            let [index, ty] = argument.as_array_mut()?.as_mut_slice() else {
                return None;
            };
            index.as_u64()?;
            *ty = lookup(ty)?;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_indirect_record_keeps_its_source_position_and_compiler_facts() {
        let text = concat!(
            "{\"k\":\"build\"}\n",
            "{\"k\":\"str\",\"v\":[\"app\",\"src/lib.rs\",\"fn_pointer\",\"app::run\",\"fn() -> u8\",\"call()\"]}\n",
            "{\"k\":\"indirect_inventory\",\"complete\":true}\n",
            "{\"k\":\"indirect_call\",\"module\":0,\"owner_file\":1,\"file\":1,\"line\":9,\"kind\":2,\"item\":3,\"signature\":4,\"expression\":5}\n",
            "{\"k\":\"end\",\"lines\":4}\n"
        );
        let (_, rows, complete) = load(text).unwrap();
        let call = &rows[1];
        assert!(complete);
        assert_eq!(call["module"], "app");
        assert_eq!(call["file"], "src/lib.rs");
        assert_eq!(call["kind"], "fn_pointer");
        assert_eq!(call["line"], 9);
        assert_eq!(call["item"], "app::run");
        assert_eq!(call["signature"], "fn() -> u8");
        assert_eq!(call["expression"], "call()");
    }

    #[test]
    fn a_bad_row_leaves_the_other_compiler_observations_visible() {
        let text = concat!(
            "{\"k\":\"build\"}\n",
            "{\"k\":\"str\",\"v\":[\"app\",\"src/lib.rs\",\"callback_handover\",\"dyn Fn()\"]}\n",
            "{\"k\":\"indirect_inventory\",\"complete\":true}\n",
            "{\"k\":\"indirect_call\",\"module\":0,\"owner_file\":1,\"file\":1,\"line\":9,\"kind\":2,\"callbacks\":[[0,3]]}\n",
            "{\"k\":\"indirect_call\",\"module\":99}\n",
            "{\"k\":\"end\",\"lines\":5}\n"
        );
        let (_, rows, complete) = load(text).unwrap();
        assert!(!complete);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["callbacks"], serde_json::json!([[0, "dyn Fn()"]]));
    }
}
