// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The measured limit rule and its repository-relative path selector (AD-1870, AD-4113).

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
    /// What a limit rule measures.
    Metric {
        /// The physical line count of one file.
        PhysicalLines,
    }
);

closed_enum!(
    /// The thing that a metric counts one value for.
    Unit {
        /// One repository file.
        File,
    }
);

impl Metric {
    /// Whether the metric has a reading for the unit. No wildcard arm: a new metric must decide.
    fn allows(self, unit: Unit) -> bool {
        match self {
            Metric::PhysicalLines => matches!(unit, Unit::File),
        }
    }
}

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
    LocalLimit {
        /// The exact target of the application.
        scope: LimitScope,
        /// Local maximum, inclusive.
        #[schemars(range(min = 1))]
        max: u64,
    }
);

record!(
    pub(crate),
    /// A ceiling for one metric of the selected files.
    Limit {
        /// The common fields of a rule.
        #[serde(flatten)]
        head: RuleHead,
        /// What the rule measures.
        metric: Metric,
        /// The thing that has one value.
        unit: Unit,
        /// The largest allowed value, inclusive.
        max: u64,
        /// The paths to measure.
        source: FileSource,
        /// Tighten the base ceiling for selected owners or modules.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[schemars(length(min = 1))]
        applications: Vec<LocalLimit>,
        /// Omission preserves the original binding rule.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(with = "RuleEffect")]
        effect: Option<RuleEffect>,
    }
);

impl Limit {
    /// Resolve the default once for all consumers.
    pub(crate) fn binding(&self) -> bool {
        matches!(self.effect, None | Some(RuleEffect::Enforce))
    }
}

fn applications(raw: Option<&Json>, label: &str, base: u64) -> Parsed<Vec<LocalLimit>> {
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
        let entry = fields(row, &["scope", "max"], &[], &at)?;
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
        let max = positive(present(entry, "max", &at)?, &at)?;
        if max >= base {
            return Err(invalid(format!("{at} must lower the rule max")));
        }
        limits.push(LocalLimit { scope, max });
    }
    Ok(limits)
}

fn word<T: serde::de::DeserializeOwned>(
    item: &crate::json::Object,
    field: &str,
    label: &str,
    allowed: &str,
) -> Parsed<T> {
    let text: String = crate::read::nonempty(present(item, field, label)?, label)?;
    crate::words::value_of(&text)
        .ok_or_else(|| invalid(format!("{label}.{field} must be {allowed}")))
}

pub(crate) fn parse(raw: &Json, label: &str) -> Parsed<Limit> {
    let (item, head) = rule_record(raw, RuleKind::Limit, label)?;
    let metric: Metric = word(item, "metric", label, "physical_lines")?;
    let unit: Unit = word(item, "unit", label, "file")?;
    if !metric.allows(unit) {
        return Err(invalid(format!(
            "{label}.metric {} cannot count the unit {}",
            crate::words::spelling(&metric),
            crate::words::spelling(&unit)
        )));
    }
    let max = positive(present(item, "max", label)?, &format!("{label}.max"))?;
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
    Ok(Limit {
        effect,
        applications: applications(crate::read::given(item, "applications"), label, max)?,
        head,
        source: FileSource {
            include,
            exclude,
            exclude_present: crate::json::has(source, "exclude"),
        },
        metric,
        unit,
        max,
    })
}
