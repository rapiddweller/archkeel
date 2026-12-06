// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the written records of verified compiler units.

use crate::type_reach_written::Written;
use archkeel_facts::door::SourceTarget;
use archkeel_facts::type_reach::Config;
use serde_json::Value;
use std::path::Path;

/// Written records for one configuration.
#[derive(Default)]
pub struct Facts {
    pub(crate) written: Written,
    pub(crate) analysis_written: Option<Written>,
    pub(crate) analysis_matrix_complete: bool,
    pub(crate) configuration: Config,
}

impl Facts {
    /// Read only the units of the verified configuration.
    pub fn load_dir(dir: &Path, units: &[String]) -> Option<Facts> {
        let mut facts = Facts::default();
        for unit in units {
            let path = dir.join(format!("{unit}.jsonl"));
            facts.absorb(&std::fs::read_to_string(path).ok()?)?;
        }
        Some(facts)
    }

    pub(crate) fn absorb(&mut self, text: &str) -> Option<()> {
        let mut lines = text.lines().peekable();
        let build: Value = serde_json::from_str(lines.next()?).ok()?;
        let target_kind = build
            .get("target_kind")
            .map(|kind| serde_json::from_value(kind.clone()))
            .transpose()
            .ok()?;
        if build.get("test")?.as_bool()? || target_kind == Some(SourceTarget::Test) {
            return Some(());
        }
        let table: Value = serde_json::from_str(lines.next()?).ok()?;
        if table.get("k")?.as_str()? != "str" {
            return None;
        }
        let names: Vec<String> = table
            .get("v")?
            .as_array()?
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        while let Some(line) = lines.next() {
            let record: Value = serde_json::from_str(line).ok()?;
            self.read_record(&record, &names, target_kind, lines.peek().is_none())?;
        }
        Some(())
    }

    fn read_record(
        &mut self,
        record: &Value,
        names: &[String],
        target_kind: Option<SourceTarget>,
        last: bool,
    ) -> Option<()> {
        let kind = record.get("k")?.as_str()?;
        match kind {
            "door_site" | "door_bindings" | "door_unlocated" | "cfg_gate" => {
                if !record.get("test").map_or(Some(false), Value::as_bool)? {
                    self.written.read(kind, record, names, target_kind)?;
                }
            }
            "signature_type" => {
                let receipt = serde_json::from_value(record.clone()).ok()?;
                self.written.signature_types.push(receipt);
            }
            "indirect_inventory" | "indirect_call" | "test_registration" => {}
            "end" if last => {}
            _ => self.written.unrecognized_record = true,
        }
        Some(())
    }
}
