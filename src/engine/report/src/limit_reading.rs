// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one reading of a limit rule that findings and observations publish.

use archkeel_contract::{Metric, Unit};
use archkeel_eval::FileReading;
use serde::Serialize;

/// A measured value beside its maximum, with the metric and unit that name it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct LimitReading {
    metric: Metric,
    unit: Unit,
    value: u64,
    max: u64,
    limit_scope: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    largest_files: Vec<(String, u64)>,
}

impl From<&FileReading> for LimitReading {
    fn from(row: &FileReading) -> Self {
        Self {
            metric: row.metric,
            unit: row.unit,
            value: row.value,
            max: row.max,
            limit_scope: row.limit_scope.clone(),
            largest_files: row.largest_files.clone(),
        }
    }
}
