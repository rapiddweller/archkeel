// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the string table in a Rust compiler analysis receipt.

use archkeel_facts::identity::sha256_hex;
use serde_json::Value;
use std::collections::BTreeSet;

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
) -> Option<()> {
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
    Some(())
}

/// Only successful decoding of the exact string table, rows and trailer is reusable.
/// Headers and their bindings are always checked independently, even on a hit.
#[derive(Default)]
pub(super) struct CheckedBodies(BTreeSet<String>);

impl CheckedBodies {
    pub(super) fn header(&mut self, text: &str) -> Option<Value> {
        let (header, body) = split(text)?;
        let digest = sha256_hex(body.as_bytes());
        if !self.0.contains(&digest) {
            if !decode(body, None)? {
                return None;
            }
            self.0.insert(digest);
        }
        Some(header)
    }
}

fn split(text: &str) -> Option<(Value, &str)> {
    let (header, body) = text.split_once('\n')?;
    Some((serde_json::from_str(header).ok()?, body))
}

pub(super) fn load(text: &str) -> Option<(Value, Vec<Value>, bool)> {
    let (header, body) = split(text)?;
    let mut records = Vec::new();
    let complete = decode(body, Some(&mut records))?;
    Some((header, records, complete))
}

fn decode(body: &str, mut records: Option<&mut Vec<Value>>) -> Option<bool> {
    let mut lines = body.lines();
    let end: Value = serde_json::from_str(lines.next_back()?).ok()?;
    let table: Value = serde_json::from_str(lines.next()?).ok()?;
    if end.get("k")?.as_str()? != "end" || table.get("k")?.as_str()? != "str" {
        return None;
    }
    let names = table.get("v")?.as_array()?;
    if !names.iter().all(Value::is_string) {
        return None;
    }
    let mut count = 2; // build and string table
    let mut complete = true;
    for line in lines {
        count += 1;
        let record = serde_json::from_str(line)
            .ok()
            .and_then(|mut record: Value| {
                if record.get("k")?.as_str()? == "indirect_call" {
                    resolve_call_names(&mut record, names)?;
                }
                Some(record)
            });
        if let Some(record) = record {
            if let Some(rows) = &mut records {
                rows.push(record);
            }
        } else {
            complete = false;
        }
    }
    (end.get("lines")?.as_u64()? == count).then_some(complete)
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
    fn sharing_a_body_preserves_each_header_and_never_approves_a_changed_row() {
        let text = concat!(
            "{\"cfg\":\"default\"}\n",
            "{\"k\":\"str\",\"v\":[\"app\"]}\n",
            "{\"k\":\"indirect_call\",\"module\":0,\"owner_file\":0,\"file\":0,\"kind\":0}\n",
            "{\"k\":\"end\",\"lines\":3}\n"
        );
        let mut verification = crate::rustc_facts_analysis_cache::VerificationCache::default();
        assert_eq!(verification.bodies.header(text).unwrap()["cfg"], "default");
        verification.clear_sources();
        let checked = &mut verification.bodies;
        assert_eq!(checked.0.len(), 1);
        let other = text.replace("default", "other");
        assert_eq!(checked.header(&other).unwrap()["cfg"], "other");
        assert!(checked.header(&text.replace("[\"app\"]", "[]")).is_none());
        assert!(checked
            .header(&text.replace("\"str\"", "\"wrong\""))
            .is_none());
        assert!(checked.header(&text.replace("\"app\"", "42")).is_none());
        let bad = text.replace("\"kind\":0", "\"kind\":1");
        assert!(checked.header(&bad).is_none());
        assert!(checked.header(&bad).is_none());
        assert!(checked
            .header(&text.replace("\"lines\":3", "\"lines\":4"))
            .is_none());
        assert!(checked
            .header(&text.replace("{\"cfg\"", "broken"))
            .is_none());
    }

    #[test]
    fn an_impossible_end_count_refuses_the_receipt() {
        let text = concat!(
            "{\"k\":\"build\"}\n",
            "{\"k\":\"str\",\"v\":[]}\n",
            "{\"k\":\"end\",\"lines\":18446744073709551615}\n"
        );
        assert!(load(text).is_none());
    }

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
        assert!(CheckedBodies::default().header(text).is_none());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["callbacks"], serde_json::json!([[0, "dyn Fn()"]]));
    }
}
