// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Python requirement of the scanned project, as `runtime.python_requirement` reads it:
//! `project.requires-python`, else the `python` dependency of Poetry with its caret written out.

use archkeel_facts::envelope::validation::versioned_owner;
use archkeel_facts::envelope::{RequirementState, TargetSource};
use archkeel_facts::pinned_names;
use archkeel_facts::request::{Interpreter, PythonRequest, PythonSettings};
use archkeel_source::{ReadScope, SourceTree};
use toml::value::{Datetime, Offset};
use toml::{Table, Value};

use crate::inputs::PYPROJECT;
use crate::setuptools::{manifest_folders, setup_cfg_folders};

/// A request whose target is selected (AD-753): the interpreter is not an `Option` that a reader
/// must unwrap, and the source of the target travels with it. `Prepared::of` is the one place
/// that selects the target for a collection and the check that it did not change.
pub(crate) struct Prepared {
    pub request: PythonRequest,
    pub manifest: String,
    pub discovery: bool,
    pub interpreter: Interpreter,
    pub source: TargetSource,
    pub navigation: bool,
    /// Authoritative `scan.exclude` paths/globs forwarded from the contract node walk.
    pub excluded: Vec<String>,
    /// The paths that the collector reads.
    pub scope: ReadScope,
}

impl Prepared {
    /// Resolve the target of a request inside the collector, without running Python.
    /// The standalone collector binary reads the whole tree; its AD-334 request has no listing.
    pub(crate) fn of(request: &PythonRequest) -> Result<Self, String> {
        // Whole tree: the binary serves no store, so its read cannot change a stored verdict.
        Self::at(request, None, ReadScope::Whole)
    }

    pub(crate) fn at(
        request: &PythonRequest,
        project: Option<&str>,
        scope: ReadScope,
    ) -> Result<Self, String> {
        let mut source_tree = SourceTree::scoped(&request.source.root, scope.clone());
        let manifest = project.unwrap_or(PYPROJECT);
        let (interpreter, source) = select_target(
            &mut source_tree,
            &request.resolver,
            manifest,
            project.is_some(),
        )?;
        Ok(Self {
            request: request.clone(),
            manifest: manifest.to_owned(),
            discovery: project.is_some(),
            navigation: false,
            excluded: Vec::new(),
            scope,
            interpreter,
            source,
        })
    }
}

/// The first Python version that the collector supports.
const FIRST: [u32; 3] = [3, 11, 0];

/// The range starts below `FIRST` and holds it.
fn holds_first((lower, upper): ([u32; 3], Option<[u32; 3]>)) -> bool {
    lower < FIRST && upper.is_none_or(|end| FIRST < end)
}

/// Select the grammar and standard library from the source tree and the configured target.
fn select_target(
    source_tree: &mut SourceTree,
    settings: &PythonSettings,
    manifest: &str,
    discovery: bool,
) -> Result<(Interpreter, TargetSource), String> {
    if let Some(interpreter) = &settings.interpreter {
        return Ok((interpreter.clone(), TargetSource::Legacy));
    }
    let (required, state) = requirement(source_tree, manifest);
    let (selected, source) = if let Some(value) = &settings.python {
        (
            (value.split('.').count() == 2)
                .then(|| version(value))
                .flatten(),
            TargetSource::Config,
        )
    } else if let Some(required) = &required {
        (
            bounds(required).map(|range| {
                if discovery && holds_first(range) {
                    FIRST
                } else {
                    range.0
                }
            }),
            TargetSource::Requirement,
        )
    } else if matches!(
        state,
        RequirementState::MetadataMissing | RequirementState::RequirementMissing
    ) {
        (Some([3, 14, 0]), TargetSource::Default)
    } else {
        return Err(
            "cannot read the Python requirement; set python = \"3.13\" in [scan]".to_owned(),
        );
    };
    let Some([3, minor @ 11..=14, patch]) = selected else {
        let wanted = selected.map_or_else(
            || {
                settings
                    .python
                    .as_deref()
                    .unwrap_or("an unknown version")
                    .to_owned()
            },
            |[major, minor, patch]| format!("{major}.{minor}.{patch}"),
        );
        let step = match &required {
            Some(range) if settings.python.is_none() && bounds(range).is_some_and(holds_first) => {
                format!("{range} allows 3.11: write archkeel.toml with language, namespace, roots and python = \"3.11\" in [scan]")
            }
            _ => "set python = \"3.13\" in [scan]".to_owned(),
        };
        return Err(format!("Python target {wanted} is unsupported or unread; the collector supports Python 3.11–3.14; {step}"));
    };
    let version = format!("3.{minor}.{patch}");
    let owner = versioned_owner("archkeel-python-analyzer", &version);
    let stdlib_module_names = pinned_names(&owner)
        .ok_or_else(|| format!("Python 3.{minor} has no standard-library table"))?
        .into_iter()
        .map(str::to_owned)
        .collect();
    Ok((
        Interpreter {
            version: version.try_into()?,
            stdlib_module_names,
            builtin_module_names: Vec::new(),
        },
        source,
    ))
}

/// True when the project can run on Python 3.14 or later, where a method annotation reads the
/// class namespace when it is evaluated (PEP 649, #1523): the run reads it as 3.14, or its
/// `requires-python` range does not end at or below 3.14. A range that the collector cannot read
/// can allow 3.14. Without a range, a `python` setting below 3.14 is the statement of the project.
pub(crate) fn lazy_annotations(
    source_tree: &mut SourceTree,
    settings: &PythonSettings,
    minor: u8,
    manifest: &str,
) -> bool {
    if minor >= 14 {
        return true;
    }
    match requirement(source_tree, manifest) {
        (Some(required), _) => {
            bounds(&required).is_none_or(|(_, upper)| upper.is_none_or(|end| end > [3, 14, 0]))
        }
        (None, RequirementState::MetadataMissing | RequirementState::RequirementMissing) => {
            settings.python.is_none()
        }
        (None, _) => true,
    }
}

/// Read numeric `>=` and `<` clauses only: the lower bound and the upper bound of the range.
fn bounds(required: &str) -> Option<([u32; 3], Option<[u32; 3]>)> {
    let (mut lower, mut upper) = (None, None::<[u32; 3]>);
    for clause in required.split(',').map(str::trim) {
        if let Some(value) = clause.strip_prefix(">=") {
            let found = version(value)?;
            lower = Some(lower.map_or(found, |old: [u32; 3]| old.max(found)));
        } else {
            let found = version(clause.strip_prefix('<')?)
                .or_else(|| major_only(clause.strip_prefix('<')?))?;
            upper = Some(upper.map_or(found, |old| old.min(found)));
        }
    }
    Some((lower?, upper))
}

/// `4` in `<4`: the first version of that major.
fn major_only(text: &str) -> Option<[u32; 3]> {
    text.trim().parse().ok().map(|major| [major, 0, 0])
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().map(str::parse).transpose().ok()?.unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    Some([major, minor, patch])
}

/// The table of `pyproject.toml` as `tomllib` reads it, or `None` when it refuses the file.
fn pyproject(source_tree: &mut SourceTree, manifest: &str) -> Option<Table> {
    parse_manifest(&source_tree.read(manifest)?)
}

fn parse_manifest(bytes: &[u8]) -> Option<Table> {
    std::str::from_utf8(bytes)
        .ok()
        // `read_text` keeps a byte order mark, and `tomllib` refuses it.
        .filter(|text| !text.starts_with('\u{feff}'))
        .and_then(|text| text.parse::<Table>().ok())
        .filter(|table| table.values().all(python_values))
}

/// The table of `pyproject.toml` that declares a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptTable {
    /// `[project.scripts]`.
    Console,
    /// `[project.gui-scripts]`.
    Gui,
}

/// One script that `pyproject.toml` declares: its name and the `module:function` target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// The table that declares it.
    pub table: ScriptTable,
    /// The script name, the key of the table.
    pub name: String,
    /// The `module:function` value.
    pub target: String,
}

/// The scripts of `project.scripts` and `project.gui-scripts` (#2040). A missing
/// `pyproject.toml` declares none. A file or a script value that cannot be read is an error:
/// the list is then unknown, not empty.
pub fn scripts(root: &str, manifest: &str, scope: ReadScope) -> Result<Vec<Script>, String> {
    source_tree_scripts(&mut SourceTree::scoped(root, scope), manifest)
}

pub(crate) fn source_tree_scripts(
    source_tree: &mut SourceTree,
    manifest: &str,
) -> Result<Vec<Script>, String> {
    if manifest.ends_with("setup.py") {
        return Err("dynamic setup.py entry points are not evaluated".into());
    }
    if !source_tree.is_file(manifest) {
        return Ok(Vec::new());
    }
    let table = pyproject(source_tree, manifest).ok_or("cannot be read")?;
    let project = match table.get("project") {
        None => return Ok(Vec::new()),
        Some(value) => value.as_table().ok_or("project is not a table")?,
    };
    let mut found = Vec::new();
    for (key, kind) in [
        ("scripts", ScriptTable::Console),
        ("gui-scripts", ScriptTable::Gui),
    ] {
        let Some(declared) = project.get(key) else {
            continue;
        };
        let entries = declared
            .as_table()
            .ok_or_else(|| format!("project.{key} is not a table"))?;
        for (name, target) in entries {
            let target = target
                .as_str()
                .ok_or_else(|| format!("project.{key}.{name} is not a string"))?;
            found.push(Script {
                table: kind,
                name: name.clone(),
                target: target.to_owned(),
            });
        }
    }
    Ok(found)
}

/// The requirement and its state.
pub(crate) fn requirement(
    source_tree: &mut SourceTree,
    manifest: &str,
) -> (Option<String>, RequirementState) {
    if manifest.ends_with("setup.py") {
        return (None, RequirementState::MetadataMissing);
    }
    if !source_tree.is_file(manifest) {
        // A link out of the source tree or a directory is not valid metadata; nothing is missing.
        let invalid = SourceTree::is_link(source_tree, manifest) || source_tree.is_dir(manifest);
        let state = if invalid {
            RequirementState::MetadataInvalid
        } else {
            RequirementState::MetadataMissing
        };
        return (None, state);
    }
    let Some(table) = pyproject(source_tree, manifest) else {
        return (None, RequirementState::MetadataInvalid);
    };
    let declared = table
        .get("project")
        .and_then(Value::as_table)
        .and_then(|project| project.get("requires-python"));
    let required = match declared {
        Some(value) => value.as_str().map(str::to_owned),
        None => match poetry_python(&table) {
            Err(state) => return (None, state),
            Ok(text) => Some(normalize_caret(text)),
        },
    };
    match required {
        Some(text) if !py_strip(&text).is_empty() => (Some(text), RequirementState::Declared),
        _ => (None, RequirementState::RequirementInvalid),
    }
}

/// `tool.poetry.dependencies.python`: missing, not a nonblank string, or its text.
/// Whether `tomllib` can build each value: it turns a datetime into a Python `datetime`, `date`
/// or `time`, which refuses what TOML allows, for example the leap second `23:59:60`.
fn python_values(value: &Value) -> bool {
    match value {
        Value::Datetime(datetime) => python_datetime(datetime),
        Value::Array(items) => items.iter().all(python_values),
        Value::Table(table) => table.values().all(python_values),
        _ => true,
    }
}

fn python_datetime(datetime: &Datetime) -> bool {
    let date = datetime.date.is_none_or(|date| {
        let leap = date.year % 4 == 0 && (date.year % 100 != 0 || date.year % 400 == 0);
        let days = match date.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        (1..=9999).contains(&date.year) && (1..=days).contains(&date.day)
    });
    let time = datetime
        .time
        .is_none_or(|time| time.hour <= 23 && time.minute <= 59 && time.second <= 59);
    // `timezone` takes an offset strictly between -24 and 24 hours.
    let offset = match datetime.offset {
        Some(Offset::Custom { minutes }) => minutes.unsigned_abs() < 24 * 60,
        _ => true,
    };
    date && time && offset
}

fn poetry_python(table: &Table) -> Result<&str, RequirementState> {
    let dependencies = table
        .get("tool")
        .and_then(Value::as_table)
        .and_then(|tool| tool.get("poetry"))
        .and_then(Value::as_table)
        .and_then(|poetry| poetry.get("dependencies"))
        .and_then(Value::as_table);
    let Some(python) = dependencies.and_then(|found| found.get("python")) else {
        return Err(RequirementState::RequirementMissing);
    };
    match python.as_str() {
        Some(text) if !py_strip(text).is_empty() => Ok(text),
        _ => Err(RequirementState::RequirementInvalid),
    }
}

/// `_normalize_poetry_caret`: `^X.Y.Z` (X without a leading zero) is `>=X.Y.Z,<X+1.0`.
fn normalize_caret(required: &str) -> String {
    let Some(version) = py_strip(required).strip_prefix('^') else {
        return required.to_owned();
    };
    let parts: Vec<&str> = version.split('.').collect();
    let digits = |part: &&str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let first = parts[0];
    if parts.len() > 3 || !parts.iter().all(digits) || first.starts_with('0') {
        return required.to_owned();
    }
    match first
        .parse::<u64>()
        .ok()
        .and_then(|major| major.checked_add(1))
    {
        Some(next) => format!(">={version},<{next}.0"),
        None => required.to_owned(),
    }
}

/// `str.strip()`: Python also strips the separators U+001C to U+001F.
fn py_strip(text: &str) -> &str {
    text.trim_matches(|character: char| {
        character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
    })
}

/// The package folders that the build backend declares: maturin, else setuptools.
pub fn python_source(
    manifest: Option<&[u8]>,
    setup_cfg: Option<&[u8]>,
) -> Result<Vec<String>, String> {
    let table = match manifest {
        Some(bytes) => parse_manifest(bytes).ok_or("invalid Python project manifest")?,
        None => Table::new(),
    };
    let maturin = table.get("tool").and_then(|tool| tool.get("maturin"));
    let mut folders = match maturin.and_then(|maturin| maturin.get("python-source")) {
        Some(Value::String(folder)) => vec![folder.clone()],
        Some(_) => return Err("python-source must be a relative path".into()),
        None => manifest_folders(&table),
    };
    if folders.is_empty() {
        let text = std::str::from_utf8(setup_cfg.unwrap_or_default());
        folders = setup_cfg_folders(text.map_err(|_| "setup.cfg is not UTF-8")?);
    }
    let outside =
        |path: &String| path.is_empty() || path.starts_with('/') || path.contains([':', '\\']);
    if folders.iter().any(outside) {
        return Err("a declared package folder must be inside the project".into());
    }
    Ok(folders)
}

#[cfg(test)]
#[path = "../tests/unit/requirement_tests.rs"]
mod tests;
