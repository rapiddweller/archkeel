// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The file size limit and its repository-relative path selector (AD-1870).

use schemars::JsonSchema;
use serde::Serialize;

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

closed_enum!(
    /// How an explicitly configured check contributes to verification.
    RuleEffect {
        /// Publish every measurement without a decision.
        Measure,
        /// Publish excesses as observations.
        Warn,
        /// Bind the rule to the run verdict.
        Enforce,
    }
);

/// An exact identity from the component contract or the measured module graph.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LimitScope {
    /// Stable contract component ID.
    Component(String),
    /// Qualified module identity.
    Module(String),
}

record!(
    pub(crate),
    /// A local ceiling inside the rule's original file selection.
    LineLimit {
        /// The exact target of the application.
        scope: LimitScope,
        /// Local maximum, inclusive.
        #[schemars(range(min = 1))]
        max_lines: u64,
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
        /// Tighten the base ceiling for selected owners or modules.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[schemars(length(min = 1))]
        applications: Vec<LineLimit>,
        /// Omission preserves the original binding rule.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(with = "RuleEffect")]
        effect: Option<RuleEffect>,
    }
);

impl FileSize {
    /// Resolve the default once for all consumers.
    pub(crate) fn binding(&self) -> bool {
        matches!(self.effect, None | Some(RuleEffect::Enforce))
    }
}

fn applications(raw: Option<&Json>, label: &str, base: u64) -> Parsed<Vec<LineLimit>> {
    use crate::read::{given, nonempty};
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let Json::Array(rows) = raw else {
        return Err(invalid(format!("{label}.applications must be an array")));
    };
    if rows.is_empty() {
        return Err(invalid(format!("{label}.applications must not be empty")));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut limits = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let at = format!("{label}.applications[{index}]");
        let entry = fields(row, &["scope", "max_lines"], &[], &at)?;
        let target = fields(
            present(entry, "scope", &at)?,
            &[],
            &["component", "module"],
            &at,
        )?;
        let scope = match (given(target, "component"), given(target, "module")) {
            (Some(value), None) => LimitScope::Component(nonempty(value, &at)?),
            (None, Some(value)) => LimitScope::Module(nonempty(value, &at)?),
            _ => {
                return Err(invalid(format!(
                    "{at}.scope requires exactly one component or module"
                )))
            }
        };
        if !seen.insert(scope.clone()) {
            return Err(invalid(format!("{at} repeats a limit scope")));
        }
        let max_lines = positive(present(entry, "max_lines", &at)?, &at)?;
        if max_lines >= base {
            return Err(invalid(format!("{at} must lower the global max_lines")));
        }
        limits.push(LineLimit { scope, max_lines });
    }
    Ok(limits)
}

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
    let effect = crate::read::given(item, "effect")
        .map(|raw| {
            let word: String = crate::read::nonempty(raw, label)?;
            crate::words::value_of(&word)
                .ok_or_else(|| invalid(format!("{label}.effect must be measure, warn or enforce")))
        })
        .transpose()?;
    Ok(FileSize {
        effect,
        applications: applications(crate::read::given(item, "applications"), label, max_lines)?,
        head,
        source: FileSource {
            include,
            exclude,
            exclude_present: crate::json::has(source, "exclude"),
        },
        max_lines,
    })
}
