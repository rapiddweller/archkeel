// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The file size limit and its repository-relative path selector (AD-1870).

use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::model::{RuleHead, RuleKind};
use crate::paths::normal_relative_path;
use crate::read::{fields, listed_strings, positive, present, rule_record, strings_field};

record!(
    pub(crate),
    /// A set of repository-relative Git glob patterns.
    FileSource {
        /// The patterns that select files.
        include: Vec<String>,
        /// The patterns that remove files from the selected set.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        exclude: Vec<String>,
        /// Whether the source states the exclude list.
        #[serde(skip)]
        exclude_present: bool,
    }
);

record!(
    pub(crate),
    /// A physical line limit for the selected files.
    FileSize {
        /// The common fields of a rule.
        #[serde(flatten)]
        head: RuleHead,
        /// The paths to measure.
        source: FileSource,
        /// The largest allowed line count.
        max_lines: u64,
    }
);

pub(crate) fn parse(raw: &Json, label: &str) -> Parsed<FileSize> {
    let (item, head) = rule_record(raw, RuleKind::FileSize, label)?;
    let max_lines = positive(
        present(item, "max_lines", label)?,
        &format!("{label}.max_lines"),
    )?;
    let name = format!("{label}.source");
    let source = fields(
        present(item, "source", label)?,
        &["include"],
        &["exclude"],
        &name,
    )?;
    let include: Vec<String> = strings_field(source, "include", &name, true)?;
    let exclude: Vec<String> = listed_strings(source, "exclude", &name)?;
    for pattern in include.iter().chain(&exclude) {
        if pattern == "."
            || !normal_relative_path(pattern)
            || pattern.contains(['\0', ':', '?', '[', ']'])
            || pattern
                .split('/')
                .any(|part| part != "**" && part.contains("**"))
        {
            return Err(invalid(format!(
                "{name}: invalid repository path pattern {pattern:?}"
            )));
        }
    }
    Ok(FileSize {
        head,
        source: FileSource {
            include,
            exclude,
            exclude_present: crate::json::has(source, "exclude"),
        },
        max_lines,
    })
}
