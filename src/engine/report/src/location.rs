// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source locations of the recorded evidence, as the frame and the stores publish them.

use std::collections::BTreeMap;

use archkeel_facts::envelope::Facts;
use schemars::JsonSchema;
use serde::Serialize;

/// Where one evidence record points.
#[derive(Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(description = "")]
pub struct Location {
    /// Repository-relative path.
    pub path: String,
    /// 1-based line, or zero when the source has no line.
    pub line: i64,
    /// Last line of the span.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_line: Option<i64>,
    /// Column of the start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<i64>,
}

/// The location of each evidence record of one collection.
pub fn recorded_locations(facts: &Facts) -> BTreeMap<String, Location> {
    facts
        .evidence
        .iter()
        .map(|evidence| {
            (
                evidence.id.as_str().to_owned(),
                Location {
                    path: evidence.file.clone(),
                    line: evidence.line.max(0),
                    end_line: Some(evidence.end_line),
                    column: Some(evidence.column),
                },
            )
        })
        .collect()
}
