// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the string table in a linked Rust compiler receipt.

use serde_json::Value;

pub(super) fn load(text: &str) -> Option<(String, Vec<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    let end: Value = serde_json::from_str(lines.last()?).ok()?;
    let table: Value = serde_json::from_str(lines.get(1)?).ok()?;
    if end.get("k")?.as_str()? != "end" || end.get("lines")?.as_u64()? + 1 != lines.len() as u64 {
        return None;
    }
    let names = table.get("v")?.as_array()?;
    let mut records = Vec::new();
    for line in lines.get(2..lines.len() - 1)? {
        let mut record: Value = serde_json::from_str(line).ok()?;
        if record.get("k")?.as_str()? == "indirect_call" {
            resolve_call_names(&mut record, names)?;
        }
        records.push(record.to_string());
    }
    Some((lines.first()?.to_string(), records))
}

fn resolve_call_names(record: &mut Value, names: &[Value]) -> Option<()> {
    let lookup = |value: &Value| names.get(usize::try_from(value.as_u64()?).ok()?).cloned();
    for key in ["module", "owner_file", "file", "kind"] {
        record[key] = lookup(record.get(key)?)?;
    }
    for key in [
        "item",
        "expression",
        "receiver",
        "method",
        "signature",
        "callbacks",
    ] {
        if let Some(value) = record.get(key).filter(|value| !value.is_null()) {
            record[key] = lookup(value)?;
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
        let (_, rows) = load(text).unwrap();
        let call: Value = serde_json::from_str(&rows[1]).unwrap();
        assert_eq!(call["module"], "app");
        assert_eq!(call["file"], "src/lib.rs");
        assert_eq!(call["kind"], "fn_pointer");
        assert_eq!(call["line"], 9);
        assert_eq!(call["item"], "app::run");
        assert_eq!(call["signature"], "fn() -> u8");
        assert_eq!(call["expression"], "call()");
    }
}
