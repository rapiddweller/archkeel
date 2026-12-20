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
#[path = "../../../tests/unit/rustc_facts_records_tests.rs"]
mod tests;
