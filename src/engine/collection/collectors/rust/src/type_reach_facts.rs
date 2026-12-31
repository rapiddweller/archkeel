// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the written records of verified compiler units.

use crate::type_reach_written::Written;
use archkeel_facts::door::SourceTarget;
use archkeel_facts::type_reach::Config;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const READ_MACRO_OUTCOMES: [&str; 5] = [
    "site",
    "language",
    "standard_library",
    "outside_crate",
    "same_module",
];

/// Written records for one configuration.
#[derive(Default)]
pub(crate) struct Facts {
    pub(crate) written: Written,
    pub(crate) compiler_calls: Vec<CompilerCall>,
    pub(crate) analysis_written: Option<Written>,
    /// `true` when every `macro_call` record at `(file, line, col)` is fully read; `false` vetoes.
    pub(crate) macro_states: BTreeMap<(String, i64, i64), bool>,
    pub(crate) configuration: Config,
}

impl Facts {
    pub(crate) fn absorb<'a>(
        &mut self,
        build: &Value,
        body: impl Iterator<Item = &'a str>,
    ) -> Option<()> {
        let mut lines = body.peekable();
        let target_kind = build
            .get("target_kind")
            .map(|kind| serde_json::from_value(kind.clone()))
            .transpose()
            .ok()?;
        let navigation = build.get("navigation_calls").and_then(Value::as_bool) == Some(true);
        let written = !navigation
            && !build.get("test")?.as_bool()?
            && target_kind != Some(SourceTarget::Test);
        if !written && !navigation {
            return Some(());
        }
        let mut table: Value = serde_json::from_str(lines.next()?).ok()?;
        if table.get("k")?.as_str()? != "str" {
            return None;
        }
        let names: Vec<String> = serde_json::from_value(table.get_mut("v")?.take()).ok()?;
        let member = build.get("member_dir").and_then(Value::as_str);
        while let Some(line) = lines.next() {
            let record: Value = serde_json::from_str(line).ok()?;
            if record["k"] == "compiler_call" && navigation {
                self.compiler_calls
                    .push(CompilerCall::read(&record, &names)?);
            } else if written {
                self.read_record(&record, &names, target_kind, member, lines.peek().is_none())?;
            }
        }
        Some(())
    }

    fn read_record(
        &mut self,
        record: &Value,
        names: &[String],
        target_kind: Option<SourceTarget>,
        member: Option<&str>,
        last: bool,
    ) -> Option<()> {
        let kind = record.get("k")?.as_str()?;
        match kind {
            "door_site" | "door_bindings" | "door_unlocated" | "cfg_gate" => {
                if !record.get("test").map_or(Some(false), Value::as_bool)? {
                    self.written
                        .read(kind, record, names, target_kind, member)?;
                }
            }
            "signature_type" => {
                let receipt = serde_json::from_value(record.clone()).ok()?;
                self.written.signature_types.push(receipt);
            }
            "macro_call" => {
                let number = |key| record.get(key).and_then(Value::as_i64);
                let file = names.get(usize::try_from(number("file")?).ok()?)?.clone();
                let place = (file, number("line")?, number("col")?);
                // Any empty, unread, not_built, or unknown outcome vetoes positive coverage.
                let items = record.get("found")?.as_array()?;
                let read = !items.is_empty()
                    && items
                        .iter()
                        .all(|v| v.as_str().is_some_and(|s| READ_MACRO_OUTCOMES.contains(&s)));
                self.macro_states
                    .entry(place)
                    .and_modify(|state| *state &= read)
                    .or_insert(read);
            }
            "indirect_inventory" | "indirect_call" | "test_registration" => {}
            "end" if last => {}
            _ => self.written.unrecognized_record = true,
        }
        Some(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct Position {
    pub(crate) file: String,
    pub(crate) line: i64,
    pub(crate) column: i64,
    pub(crate) end_line: i64,
    pub(crate) end_column: i64,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct Definition {
    pub(crate) at: Position,
    pub(crate) name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct CompilerCall {
    pub(crate) source: Definition,
    pub(crate) target: Definition,
    pub(crate) site: Position,
    pub(crate) excerpt: String,
    pub(crate) macro_callsite: bool,
}

type SourcePosition = (usize, i64, i64, i64, i64, usize);

#[derive(Deserialize)]
struct Receipt {
    source: SourcePosition,
    target: SourcePosition,
    site: SourcePosition,
    macro_callsite: bool,
}

impl CompilerCall {
    fn read(record: &serde_json::Value, names: &[String]) -> Option<Self> {
        let read: Receipt = serde_json::from_value(record.clone()).ok()?;
        let location = |(file, line, column, end_line, end_column, text): SourcePosition| {
            if line < 1 || column < 0 || (end_line, end_column) <= (line, column) || end_column < 0
            {
                return None;
            }
            Some((
                Position {
                    file: names.get(file)?.clone(),
                    line,
                    column,
                    end_line,
                    end_column,
                },
                names.get(text)?.clone(),
            ))
        };
        let (source, source_name) = location(read.source)?;
        let (target, target_name) = location(read.target)?;
        let (site, excerpt) = location(read.site)?;
        if excerpt.is_empty() {
            return None;
        }
        Some(Self {
            source: Definition {
                at: source,
                name: source_name,
            },
            target: Definition {
                at: target,
                name: target_name,
            },
            site,
            excerpt,
            macro_callsite: read.macro_callsite,
        })
    }

    pub(crate) fn covered(&self, checked: &BTreeSet<String>) -> bool {
        checked.contains(&self.source.at.file)
            && checked.contains(&self.target.at.file)
            && checked.contains(&self.site.file)
    }
}
