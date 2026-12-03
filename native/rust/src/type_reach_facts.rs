// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the written records of verified compiler units.

use crate::type_reach_written::Written;
use archkeel_facts::door::SourceTarget;
use serde_json::Value;
use std::path::Path;

/// Written records for one configuration.
#[derive(Default)]
pub struct Facts {
    pub(crate) written: Written,
    pub(crate) linked_written: Option<Written>,
    pub(crate) release_matrix_complete: bool,
    pub(crate) configuration: Option<String>,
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
        let mut lines = text.lines();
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
        let names: Vec<String> = table
            .get("v")?
            .as_array()?
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        for line in lines {
            let record: Value = serde_json::from_str(line).ok()?;
            let kind = record.get("k")?.as_str()?;
            if matches!(
                kind,
                "door_site" | "door_bindings" | "door_unlocated" | "cfg_gate"
            ) && !record.get("test").map_or(Some(false), Value::as_bool)?
            {
                self.written.read(kind, &record, &names, target_kind)?;
            }
        }
        Some(())
    }
}
