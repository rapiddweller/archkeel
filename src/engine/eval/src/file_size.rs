// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve exact module and owner ceilings against the original measured file set.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{FileSize, LimitScope, RuleEffect};
use archkeel_facts::data::file_sizes::FileSizes;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::{Model, Reason};

use crate::violation::{Check, Violation};

/// A measured file and the effective ceiling, shared by findings and observations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileReading {
    /// Stable rule and path identity.
    pub id: String,
    /// ID of the declaring rule.
    pub rule: String,
    /// Repository-relative file.
    pub path: String,
    /// Observed physical lines.
    pub lines: u64,
    /// Inclusive limit.
    pub max_lines: u64,
    /// Origin of the effective ceiling.
    pub limit_scope: String,
    /// Whether this row is a measurement, warning or violation.
    pub cause: &'static str,
}

/// The files that one rule selected, counted before any warning filter (Q20).
///
/// Zero hits in a component are only a result when this denominator is published beside them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileCoverage {
    /// Selected files: the read ones and the ones that could not be read.
    pub selected: usize,
    /// Files that the scan read as UTF-8.
    pub read: usize,
    /// Read files by the label of their unique owning component.
    pub by_component: BTreeMap<String, usize>,
    /// Read files without one owning component: unowned, ambiguous, or without module evidence.
    /// `read` is the sum of `by_component` and this number.
    pub unattributed: usize,
}

/// One module row of a selected file, with its owning component.
struct Placed<'a> {
    file: &'a str,
    name: &'a str,
    owner: Option<&'a str>,
}

/// The module rows of the selected files and their owners: the one owner lookup of this rule.
fn placed<'a>(model: &'a Model, selected: &BTreeMap<String, u64>) -> Vec<Placed<'a>> {
    model
        .graph()
        .module_rows()
        .filter(|(_, module)| selected.contains_key(module.file()))
        .map(|(id, module)| Placed {
            file: module.file(),
            name: module.name(),
            owner: model
                .owner(id)
                .and_then(|owner| model.component_by_id(owner))
                .map(|component| component.label().as_text()),
        })
        .collect()
}

pub(crate) struct Assessment {
    pub(crate) files: Vec<FileReading>,
    pub(crate) holds: Vec<Reason>,
    /// Coverage needs both a measured inventory and a model.
    pub(crate) coverage: Option<FileCoverage>,
}

impl Assessment {
    pub(crate) fn into_check(self) -> Check {
        Check {
            violations: self
                .files
                .into_iter()
                .map(|row| Violation::FileSize(Box::new(row)))
                .collect(),
            holds: self.holds,
        }
    }
}

type Limits<'a> = BTreeMap<&'a str, (u64, String)>;

type Ceilings<'a> = BTreeMap<&'a str, u64>;

fn ceilings(spec: &FileSize) -> (Ceilings<'_>, Ceilings<'_>) {
    let mut components = BTreeMap::new();
    let mut modules = BTreeMap::new();
    for app in spec.applications() {
        let (map, name) = match app.scope() {
            LimitScope::Component(name) => (&mut components, name),
            LimitScope::Module(name) => (&mut modules, name),
        };
        map.insert(name.as_str(), *app.max_lines());
    }
    (components, modules)
}

fn check_coverage(
    selected: &BTreeMap<String, u64>,
    covered: &BTreeSet<&str>,
    targets: [(bool, Ceilings<'_>); 2],
    seen: &BTreeSet<(bool, &str)>,
    holds: &mut Vec<Reason>,
) {
    for path in selected.keys() {
        if !covered.contains(path.as_str()) {
            holds.push(Reason::MissingSource(format!(
                "no module evidence for {path}"
            )));
        }
    }
    for (is_module, targets) in targets {
        for name in targets.keys() {
            if !seen.contains(&(is_module, name)) {
                holds.push(Reason::MissingSource(format!(
                    "no selected file for limit scope {name}"
                )));
            }
        }
    }
}

fn local_limits<'a>(
    spec: &FileSize,
    model: &'a Model,
    rows: &[Placed<'a>],
    selected: &BTreeMap<String, u64>,
    holds: &mut Vec<Reason>,
) -> Limits<'a> {
    let mut limits = Limits::new();
    if spec.applications().is_empty() {
        return limits;
    }
    let (components, modules) = ceilings(spec);
    let mut seen = BTreeSet::new();
    let mut covered = BTreeSet::new();
    let mut unique = BTreeMap::new();
    for (_, module) in model.graph().module_rows() {
        if modules.contains_key(module.name()) {
            *unique.entry(module.name()).or_insert(0usize) += 1;
        }
    }
    for row in rows {
        let path = row.file;
        covered.insert(path);
        let mut effective = None;
        if let Some(name) = row.owner {
            if let Some(&max) = components.get(name) {
                seen.insert((false, name));
                effective = Some((max, format!("component:{name}")));
            }
        } else if !components.is_empty() {
            holds.push(Reason::MissingSource(format!("no unique owner for {path}")));
        }
        let name = row.name;
        if let Some(&max) = modules.get(name) {
            seen.insert((true, name));
            if unique.get(name) != Some(&1) {
                holds.push(Reason::MissingSource(format!("ambiguous module {name}")));
            } else if effective.as_ref().is_some_and(|(outer, _)| max > *outer) {
                holds.push(Reason::MissingSource(format!(
                    "module {name} cannot relax its component limit"
                )));
            } else {
                effective = Some((max, format!("module:{name}")));
            }
        }
        if let Some(value) = effective {
            let entry = limits.entry(path).or_insert_with(|| value.clone());
            if value < *entry {
                *entry = value;
            }
        }
    }
    check_coverage(
        selected,
        &covered,
        [(false, components), (true, modules)],
        &seen,
        holds,
    );
    holds.sort_by_key(ToString::to_string);
    holds.dedup();
    limits
}

fn coverage(
    rows: &[Placed<'_>],
    selected: &BTreeMap<String, u64>,
    unreadable: usize,
) -> FileCoverage {
    // A module without an owner makes the owner of its file unknown, so the file counts as unattributed.
    let mut owners: BTreeMap<&str, BTreeSet<Option<&str>>> = BTreeMap::new();
    for row in rows {
        owners.entry(row.file).or_default().insert(row.owner);
    }
    let mut by_component = BTreeMap::new();
    for names in owners.values() {
        if let (1, Some(Some(name))) = (names.len(), names.first()) {
            *by_component.entry((*name).to_owned()).or_insert(0) += 1;
        }
    }
    FileCoverage {
        selected: selected.len() + unreadable,
        read: selected.len(),
        unattributed: selected.len() - by_component.values().sum::<usize>(),
        by_component,
    }
}

pub(crate) fn assess(
    spec: &FileSize,
    sizes: Option<&FileSizes>,
    model: Option<&Model>,
) -> Assessment {
    let rule = spec.head().id().as_text();
    let mut result = Assessment {
        files: Vec::new(),
        holds: Vec::new(),
        coverage: None,
    };
    let Some(sizes) = sizes else {
        result
            .holds
            .push(Reason::MissingSource("no file size inventory".to_owned()));
        return result;
    };
    result.holds.extend(
        sizes
            .listing_error
            .iter()
            .cloned()
            .map(Reason::MissingSource),
    );
    result.holds.extend(
        sizes
            .unreadable
            .iter()
            .map(|path| Reason::MissingSource(format!("read {path} as UTF-8"))),
    );
    if result.holds.is_empty() && sizes.lines.is_empty() {
        result.holds.push(Reason::NoSubjects);
    }
    // Without a model, only the global ceiling is proven. Decide retains the model hold.
    let mut local = match model {
        Some(model) => {
            let rows = placed(model, &sizes.lines);
            result.coverage = Some(coverage(&rows, &sizes.lines, sizes.unreadable.len()));
            local_limits(spec, model, &rows, &sizes.lines, &mut result.holds)
        }
        None => Limits::new(),
    };
    for (path, &lines) in &sizes.lines {
        let limit = local.remove(path.as_str());
        let max_lines = limit.as_ref().map_or(*spec.max_lines(), |(n, _)| *n);
        let cause = match spec.effect() {
            Some(RuleEffect::Measure) => "file line measurement",
            _ if lines <= max_lines => continue,
            Some(RuleEffect::Warn) => "file line limit warning",
            _ => "file exceeds its line limit",
        };
        result.files.push(FileReading {
            id: stable_id("VIO", &[Part::Text(rule), Part::Text(path)]),
            rule: rule.to_owned(),
            path: path.clone(),
            lines,
            max_lines,
            limit_scope: limit.map_or_else(|| "global".to_owned(), |(_, source)| source),
            cause,
        });
    }
    result.files.sort_by(|a, b| a.id.cmp(&b.id));
    result
}

#[cfg(test)]
mod tests {
    use archkeel_contract::Rule;

    use super::*;

    fn row<'a>(file: &'a str, owner: Option<&'a str>) -> Placed<'a> {
        Placed {
            file,
            name: file,
            owner,
        }
    }

    fn lines(paths: &[&str]) -> BTreeMap<String, u64> {
        paths.iter().map(|p| ((*p).to_owned(), 1)).collect()
    }

    #[test]
    fn a_file_without_one_owner_is_unattributed_and_never_dropped() {
        let selected = lines(&["own", "mixed", "split", "none", "plain"]);
        let rows = [
            row("own", Some("a")),
            row("plain", Some("a")),
            // One module has no owner: the file must not count for `a`.
            row("mixed", Some("a")),
            row("mixed", None),
            // Two owners: the file belongs to neither.
            row("split", Some("a")),
            row("split", Some("b")),
            // `none` has no module row at all.
        ];
        let found = coverage(&rows, &selected, 2);
        assert_eq!(found.by_component, BTreeMap::from([("a".to_owned(), 2)]));
        assert_eq!((found.selected, found.read, found.unattributed), (7, 5, 3));
        assert_eq!(
            found.read,
            found.by_component.values().sum::<usize>() + found.unattributed
        );
    }

    #[test]
    fn the_model_run_publishes_a_denominator_that_adds_up() {
        let mut nodes = crate::directory_tree_tests::authorized();
        nodes[0].1["rules"] = serde_json::json!([crate::rule_kind_tests::rule(
            "R",
            "file_size",
            serde_json::json!({"source": {"include": ["src/**"]}, "max_lines": 500})
        )]);
        let model = crate::directory_tree_tests::model_set(
            &nodes,
            "src",
            |_| {},
            |settings| {
                settings.with_file_sizes(BTreeMap::from([(
                    "R".to_owned(),
                    archkeel_facts::data::file_sizes::FileSizes {
                        max_lines: 500,
                        lines: lines(&["src/data/local.ts", "src/data/remote.ts", "src/stray.ts"]),
                        unreadable: vec!["src/bad.ts".to_owned()],
                        listing_error: None,
                    },
                )]))
            },
        );
        let spec = model
            .contract()
            .rules()
            .iter()
            .find_map(|rule| match rule {
                Rule::FileSize(spec) => Some(spec),
                _ => None,
            })
            .expect("the contract has the file rule");
        let sizes = model.file_size("R");
        assert!(assess(spec, sizes, None).coverage.is_none());
        let found = assess(spec, sizes, Some(&model))
            .coverage
            .expect("a measured inventory");
        assert_eq!(found.by_component, BTreeMap::from([("data".to_owned(), 2)]));
        assert_eq!((found.selected, found.read, found.unattributed), (4, 3, 1));
    }
}
