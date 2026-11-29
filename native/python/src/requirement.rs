// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Python requirement of the scanned project, as `runtime.python_requirement` reads it:
//! `project.requires-python`, else the `python` dependency of Poetry with its caret written out.

use archkeel_facts::envelope::{RequirementState, TargetSource};
use archkeel_facts::request::{Interpreter, PythonRequest, PythonSettings};
use archkeel_snapshot::Snapshot;
use toml::value::{Datetime, Offset};
use toml::{Table, Value};

use crate::inputs::PYPROJECT;

/// A request whose target is selected (AD-753): the interpreter is not an `Option` that a reader
/// must unwrap, and the source of the target travels with it. `Prepared::of` is the one place
/// that selects the target for a collection, a dump and the check that it did not change.
pub(crate) struct Prepared {
    pub request: PythonRequest,
    pub interpreter: Interpreter,
    pub source: TargetSource,
    pub navigation: bool,
}

impl Prepared {
    /// Resolve the target of a request inside the collector, without running Python.
    pub(crate) fn of(request: &PythonRequest) -> Result<Self, String> {
        let mut snapshot = Snapshot::new(&request.snapshot.root);
        let (interpreter, source) = target(&mut snapshot, &request.resolver)?;
        Ok(Self {
            request: request.clone(),
            navigation: false,
            interpreter,
            source,
        })
    }
}

/// Select the grammar and standard library from the snapshot and the configured target.
fn target(
    snapshot: &mut Snapshot,
    settings: &PythonSettings,
) -> Result<(Interpreter, TargetSource), String> {
    if let Some(interpreter) = &settings.interpreter {
        return Ok((interpreter.clone(), TargetSource::Legacy));
    }
    let (required, state) = requirement(snapshot);
    let (selected, source) = if let Some(value) = &settings.python {
        (
            (value.split('.').count() == 2)
                .then(|| version(value))
                .flatten(),
            TargetSource::Config,
        )
    } else if let Some(required) = required {
        (supported_in(&required), TargetSource::Requirement)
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
        return Err(format!("Python target {wanted} is unsupported or unread; the collector supports Python 3.11–3.14; set python = \"3.13\" in [scan]"));
    };
    let owner = format!("archkeel-python-analyzer@3.{minor}");
    let stdlib_module_names = archkeel_facts::STANDARD_LIBRARY
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(key, name)| (key == owner).then_some(name.to_owned()))
        .collect::<Vec<_>>();
    if stdlib_module_names.is_empty() {
        return Err(format!("Python 3.{minor} has no standard-library table"));
    }
    Ok((
        Interpreter {
            version: format!("3.{minor}.{patch}").try_into()?,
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
    snapshot: &mut Snapshot,
    settings: &PythonSettings,
    minor: u8,
) -> bool {
    if minor >= 14 {
        return true;
    }
    match requirement(snapshot) {
        (Some(required), _) => {
            bounds(&required).is_none_or(|(_, upper)| upper.is_none_or(|end| end > [3, 14, 0]))
        }
        (None, RequirementState::MetadataMissing | RequirementState::RequirementMissing) => {
            settings.python.is_none()
        }
        (None, _) => true,
    }
}

/// The lowest version that the collector supports.
const LOWEST: [u32; 3] = [3, 11, 0];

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

/// The version that the requirement selects: its lower bound, or the lowest supported version
/// inside the range when the lower bound is below it (`>=3.10` is read as 3.11). A range that ends
/// at or below the lowest supported version selects its lower bound, which the caller refuses.
fn supported_in(required: &str) -> Option<[u32; 3]> {
    let (lower, upper) = bounds(required)?;
    let reaches = upper.is_none_or(|end| LOWEST < end);
    (lower < LOWEST && reaches)
        .then_some(LOWEST)
        .or(Some(lower))
}

/// The version below the supported ones that the requirement allows, when it is read as 3.11.
pub(crate) fn clamped_from(required: &str) -> Option<[u32; 3]> {
    let (lower, _) = bounds(required)?;
    (lower < LOWEST && supported_in(required) == Some(LOWEST)).then_some(lower)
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
fn pyproject(snapshot: &mut Snapshot) -> Option<Table> {
    snapshot
        .read(PYPROJECT)
        .and_then(|raw| String::from_utf8(raw).ok())
        // `read_text` keeps a byte order mark, and `tomllib` refuses it.
        .filter(|text| !text.starts_with('\u{feff}'))
        .and_then(|text| text.parse::<Table>().ok())
        .filter(|table| table.values().all(python_values))
}

/// The `testpaths` value of a pytest TOML table (#2240).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PytestPaths {
    /// The pytest table has no `testpaths` key.
    Unset,
    /// A TOML array of strings: pytest takes the items as they are.
    List(Vec<String>),
    /// A TOML string in `[tool.pytest.ini_options]`: pytest splits it with `shlex.split`.
    Text(String),
}

/// What pytest finds in one TOML file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PytestFile {
    /// The file does not exist.
    Absent,
    /// The file parses and holds no pytest table: pytest goes on to the next file.
    NoTable,
    /// The file exists, and pytest stops with an error: it does not decode or parse, the native
    /// and the legacy table are both set, or `testpaths` has a value pytest refuses.
    Refused,
    /// The pytest table, and its `testpaths`.
    Paths(PytestPaths),
}

/// The TOML file that carries pytest settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PytestToml {
    /// `pytest.toml` or `.pytest.toml`: the table `[pytest]`, native settings only.
    Native,
    /// `pyproject.toml`: `[tool.pytest.ini_options]` (legacy) or `[tool.pytest]` (native).
    Pyproject,
}

fn native_paths(options: &toml::Value, key: &str) -> PytestFile {
    match options.get(key) {
        None => PytestFile::Paths(PytestPaths::Unset),
        Some(toml::Value::Array(items)) => {
            let strings: Vec<String> = items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect();
            if strings.len() == items.len() {
                PytestFile::Paths(PytestPaths::List(strings))
            } else {
                PytestFile::Refused
            }
        }
        Some(_) => PytestFile::Refused,
    }
}

fn legacy_paths(options: &toml::Value, key: &str) -> PytestFile {
    match options.get(key) {
        Some(toml::Value::String(text)) => PytestFile::Paths(PytestPaths::Text(text.clone())),
        other => other.map_or(PytestFile::Paths(PytestPaths::Unset), |_| {
            native_paths(options, key)
        }),
    }
}

/// What pytest reads from the TOML file `name` for the option `key` (`testpaths`, `python_files`;
/// #2240). A file that exists and that pytest cannot read names no path, and pytest does not go
/// on to a file of lower priority.
pub(crate) fn pytest_toml_config(
    snapshot: &mut Snapshot,
    name: &str,
    kind: PytestToml,
    key: &str,
) -> PytestFile {
    if !snapshot.is_file(name) {
        return PytestFile::Absent;
    }
    let table = snapshot
        .read(name)
        .and_then(|raw| String::from_utf8(raw).ok())
        // `tomllib` refuses a byte order mark.
        .filter(|text| !text.starts_with('\u{feff}'))
        .and_then(|text| text.parse::<Table>().ok());
    let Some(table) = table else {
        return PytestFile::Refused;
    };
    match kind {
        PytestToml::Native => table
            .get("pytest")
            .map_or(PytestFile::Paths(PytestPaths::Unset), |table| {
                native_paths(table, key)
            }),
        PytestToml::Pyproject => {
            let Some(pytest) = table.get("tool").and_then(|tool| tool.get("pytest")) else {
                return PytestFile::NoTable;
            };
            let native_keys = pytest
                .as_table()
                .is_some_and(|keys| keys.keys().any(|key| key != "ini_options"));
            match (pytest.get("ini_options"), native_keys) {
                (Some(_), true) => PytestFile::Refused,
                (Some(legacy), false) => legacy_paths(legacy, key),
                (None, _) => native_paths(pytest, key),
            }
        }
    }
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
pub fn scripts(root: &str) -> Result<Vec<Script>, String> {
    let mut snapshot = Snapshot::new(root);
    if !snapshot.is_file(PYPROJECT) {
        return Ok(Vec::new());
    }
    let table = pyproject(&mut snapshot).ok_or("cannot be read")?;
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
pub(crate) fn requirement(snapshot: &mut Snapshot) -> (Option<String>, RequirementState) {
    if !snapshot.is_file(PYPROJECT) {
        // A link out of the snapshot or a directory is not valid metadata; nothing is missing.
        let invalid = Snapshot::is_link(snapshot, PYPROJECT) || snapshot.is_dir(PYPROJECT);
        let state = if invalid {
            RequirementState::MetadataInvalid
        } else {
            RequirementState::MetadataMissing
        };
        return (None, state);
    }
    let Some(table) = pyproject(snapshot) else {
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

#[cfg(test)]
#[path = "requirement_tests.rs"]
mod tests;
