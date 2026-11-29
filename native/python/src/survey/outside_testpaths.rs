// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Python files outside the scan roots that are test source (#2240).
//!
//! A file counts as test source when `is_test_source` says so, when it is named `conftest.py`, or
//! when it lies under a literal path of `testpaths` in the pytest configuration of the root and
//! its name matches `python_files` (default `test_*.py`, `*_test.py`). A testpath tells pytest
//! where to look; it does not make each file there a test. Test source is no product runtime: the
//! walk of `outside.rs` does not read it, as it does not read a file under `tests/`.
//! - A file that a module of the scan imports is never test source: production runs it.
//! - A `conftest.py` or a test path inside a scan root is not touched here: the scan reads it as
//!   product code. A test path that holds or equals a scan root classifies no file in that root.
//!
//! The configuration is read as pytest reads it (`_pytest.config.findpaths`, `iniconfig`):
//! - The file is the first of `pytest.ini`, `.pytest.ini` (each wins even when empty),
//!   `pyproject.toml` with a pytest table, `tox.ini` with `[pytest]`, `setup.cfg` with
//!   `[tool:pytest]`.
//! - An ini section header may end in a comment (`[pytest] # note`). A line that starts with a
//!   space or a tab continues the value of the option before it, whatever that option is; only the
//!   value of `testpaths` is read. A comment line starts with `#` or `;`.
//! - The value of `testpaths` is split with `shlex.split` (posix): `checks\ data` is one path.
//! - A glob entry, an absolute entry and an entry with `..` name no path here. A file that this
//!   reading cannot parse like pytest (a duplicate section or key, an unclosed quote, a line with no
//!   `=` or `:`) gives no test path: the files stay product code.

use std::collections::HashSet;

use archkeel_snapshot::Snapshot;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::Stmt;

use crate::discover::is_test_source;
use crate::module::Module;
use crate::requirement::{pytest_toml_config, PytestFile, PytestPaths, PytestToml};

const CONFTEST: &str = "conftest.py";

/// The collection patterns of pytest when `python_files` is not set.
const DEFAULT_PATTERNS: [&str; 2] = ["test_*.py", "*_test.py"];

/// What the pytest configuration of the root says about test files.
#[derive(Default)]
struct Config {
    /// The literal `testpaths` entries, relative, without a trailing slash.
    paths: Vec<String>,
    /// The `python_files` patterns; `None` when the option is not set.
    patterns: Option<Vec<String>>,
}

/// The test source of the root: the pytest configuration, the modules that production imports and
/// the scan roots.
pub(super) struct Tests {
    config: Config,
    /// Each dotted name that a module of the scan imports, and each prefix of it.
    imported: HashSet<String>,
    roots: Vec<String>,
}

impl Tests {
    pub(super) fn read(snapshot: &mut Snapshot, scan: &[Module], roots: &[String]) -> Self {
        let mut imports = Imports(HashSet::new());
        for module in scan {
            imports.visit_body(&module.tree.body);
        }
        Self {
            config: config(snapshot),
            imported: imports.0,
            roots: roots
                .iter()
                .map(|root| root.trim_end_matches('/').to_owned())
                .collect(),
        }
    }

    /// True when `rel` is test source for the walk outside the scan roots. Production that
    /// imports a file runs it, so such a file is never test source. A testpath only tells pytest
    /// where to look: under it, a file is test source when it is a `conftest.py` or when its name
    /// matches `python_files`. Inside a scan root, only the name rules of `is_test_source` apply.
    pub(super) fn is_test_source(&self, rel: &str) -> bool {
        if self.imports(rel) {
            return false;
        }
        if is_test_source(rel) {
            return true;
        }
        if self.in_root(rel) {
            return false;
        }
        let name = rel.rsplit('/').next().unwrap_or_default();
        name == CONFTEST
            || self
                .config
                .paths
                .iter()
                .any(|path| rel == path || self.collected(rel, name, path))
    }

    fn collected(&self, rel: &str, name: &str, path: &str) -> bool {
        let under = rel
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'));
        let patterns: Vec<&str> = match &self.config.patterns {
            Some(set) => set.iter().map(String::as_str).collect(),
            None => DEFAULT_PATTERNS.to_vec(),
        };
        under && patterns.iter().any(|pattern| fnmatch(pattern, name))
    }

    fn in_root(&self, rel: &str) -> bool {
        self.roots.iter().any(|root| {
            root == "." || root.is_empty() || rel == root || rel.starts_with(&format!("{root}/"))
        })
    }

    /// True when a module of the scan can import the Python file: its path ends in an imported name.
    fn imports(&self, rel: &str) -> bool {
        let Some(stem) = rel
            .strip_suffix("/__init__.py")
            .or_else(|| rel.strip_suffix(".py"))
            .or_else(|| rel.strip_suffix(".pyw"))
        else {
            return false;
        };
        let parts: Vec<&str> = stem.split('/').collect();
        (0..parts.len()).any(|from| self.imported.contains(&parts[from..].join(".")))
    }
}

/// The dotted names that the import statements of a module give.
struct Imports(HashSet<String>);

impl Imports {
    fn add(&mut self, dotted: &str) {
        let mut name = String::new();
        for part in dotted.split('.') {
            if !name.is_empty() {
                name.push('.');
            }
            name.push_str(part);
            self.0.insert(name.clone());
        }
    }
}

impl<'a> Visitor<'a> for Imports {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(import) => {
                for alias in &import.names {
                    self.add(alias.name.as_str());
                }
            }
            // A relative import names a module of the scan.
            Stmt::ImportFrom(from) if from.level == 0 => {
                if let Some(module) = &from.module {
                    self.add(module.as_str());
                    from.names
                        .iter()
                        .for_each(|alias| self.add(&format!("{module}.{}", alias.name)));
                }
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }
}

/// `fnmatch.fnmatchcase(name, pattern)` for `*` and `?`. A pattern with a set (`[`) or a path
/// separator matches nothing here: a file that is not called test source is read, which is safe.
fn fnmatch(pattern: &str, name: &str) -> bool {
    if pattern.contains(['[', '/']) {
        return false;
    }
    let (pattern, name): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), name.chars().collect());
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) && pattern[p] != '*' {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if let Some((sp, sn)) = star {
            p = sp + 1;
            n = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// The first file that pytest selects decides; one that exists and that pytest refuses ends the
/// search with no path.
fn config(snapshot: &mut Snapshot) -> Config {
    for name in ["pytest.toml", ".pytest.toml"] {
        if let Some(found) = toml_probe(snapshot, name, PytestToml::Native) {
            return found;
        }
    }
    for name in ["pytest.ini", ".pytest.ini"] {
        if let Some(found) = ini_probe(snapshot, name, "pytest", true) {
            return found;
        }
    }
    if let Some(found) = toml_probe(snapshot, "pyproject.toml", PytestToml::Pyproject) {
        return found;
    }
    ini_probe(snapshot, "tox.ini", "pytest", false)
        .or_else(|| ini_probe(snapshot, "setup.cfg", "tool:pytest", false))
        .unwrap_or_default()
}

/// `None` when pytest goes on to the next file.
fn toml_probe(snapshot: &mut Snapshot, name: &str, kind: PytestToml) -> Option<Config> {
    match pytest_toml_config(snapshot, name, kind, "testpaths") {
        PytestFile::Absent | PytestFile::NoTable => None,
        PytestFile::Refused => Some(Config::default()),
        PytestFile::Paths(found) => {
            let patterns = match pytest_toml_config(snapshot, name, kind, "python_files") {
                PytestFile::Paths(patterns) => words(patterns),
                _ => Some(Vec::new()),
            };
            Some(Config {
                paths: from_toml(found),
                patterns,
            })
        }
    }
}

/// `None` when pytest goes on to the next file: the file is absent, or (`tox.ini`, `setup.cfg`)
/// has no pytest section. A file that does not decode or parse gives no path.
fn ini_probe(snapshot: &mut Snapshot, name: &str, section: &str, always: bool) -> Option<Config> {
    if !snapshot.is_file(name) {
        return None;
    }
    let parsed = snapshot
        .read(name)
        .and_then(|raw| String::from_utf8(raw).ok())
        .and_then(|text| Ini::parse(&text));
    let Some(parsed) = parsed else {
        return Some(Config::default());
    };
    if !parsed.has_section(section) {
        return (!always)
            .then_some(())
            .map_or_else(|| Some(Config::default()), |()| None);
    }
    Some(Config {
        paths: parsed.testpaths(section).unwrap_or_default(),
        patterns: parsed.option_words(section, "python_files"),
    })
}

/// The words of an option value; `None` when it is not set. A value that `shlex` refuses gives no
/// word, so no file matches.
fn words(found: PytestPaths) -> Option<Vec<String>> {
    match found {
        PytestPaths::Unset => None,
        PytestPaths::List(items) => Some(items),
        PytestPaths::Text(text) => Some(shlex_split(&text).unwrap_or_default()),
    }
}

fn from_toml(found: PytestPaths) -> Vec<String> {
    words(found).map_or_else(Vec::new, |items| literal(&items))
}

/// One `name = value` of an ini file, in a section.
struct Entry {
    section: String,
    name: String,
    value: String,
}

/// An ini file as `iniconfig` reads it.
struct Ini {
    sections: Vec<String>,
    entries: Vec<Entry>,
    /// The option that a continuation line extends: a section header ends it (`iniconfig` refuses
    /// a continuation after a header).
    open: bool,
}

/// Python `str.isspace` for one character: the Unicode white space and U+001C to U+001F.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// `str.splitlines()`: Python also breaks a line at VT, FF, FS, GS, RS, NEL, LS and PS.
fn py_lines(text: &str) -> Vec<&str> {
    let breaks = [
        '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}',
        '\u{2029}',
    ];
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !breaks.contains(&c) {
            continue;
        }
        lines.push(&text[start..at]);
        start = at + c.len_utf8();
        if c == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n') {
            chars.next();
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn comment_line(line: &str) -> bool {
    let start = line.trim_start_matches(py_space);
    start.starts_with('#') || start.starts_with(';')
}

impl Ini {
    /// `None` when `iniconfig` raises: pytest then stops with an error.
    fn parse(text: &str) -> Option<Self> {
        let mut ini = Self {
            sections: Vec::new(),
            entries: Vec::new(),
            open: false,
        };
        let mut section: Option<String> = None;
        for raw in py_lines(text) {
            let line = if comment_line(raw) {
                ""
            } else {
                raw.trim_end()
            };
            if !line.is_empty() {
                ini.line(line, &mut section)?;
            }
        }
        Some(ini)
    }

    fn line(&mut self, line: &str, section: &mut Option<String>) -> Option<()> {
        if line.starts_with('[') {
            return match header(line) {
                Some(name) => self.open(name, section),
                None => self.continue_value(line.trim_matches(py_space)),
            };
        }
        if line.starts_with(py_space) {
            return self.continue_value(line.trim_matches(py_space));
        }
        let (name, value) = split_option(line)?;
        // `iniconfig`: "no section header defined".
        let section = section.as_ref()?;
        let twice = self
            .entries
            .iter()
            .any(|entry| entry.section == *section && entry.name == name);
        if twice {
            return None;
        }
        self.entries.push(Entry {
            section: section.clone(),
            name,
            value,
        });
        self.open = true;
        Some(())
    }

    fn open(&mut self, name: String, section: &mut Option<String>) -> Option<()> {
        if name.is_empty() || self.sections.contains(&name) {
            return None;
        }
        self.sections.push(name.clone());
        *section = Some(name);
        self.open = false;
        Some(())
    }

    /// A continuation line belongs to the option before it, whatever the option is.
    fn continue_value(&mut self, data: &str) -> Option<()> {
        if !self.open {
            return None;
        }
        let last = self.entries.last_mut()?;
        if last.value.is_empty() {
            last.value = data.to_owned();
        } else {
            last.value = format!("{}\n{data}", last.value);
        }
        Some(())
    }

    fn has_section(&self, section: &str) -> bool {
        self.sections.iter().any(|name| name == section)
    }

    /// The literal paths of `testpaths` in `section`; `None` when the value cannot be split.
    fn testpaths(&self, section: &str) -> Option<Vec<String>> {
        match self.option_words(section, "testpaths") {
            None => Some(Vec::new()),
            Some(words) => Some(literal(&words)),
        }
    }

    /// The words of an option; `None` when it is not set. A value that `shlex` refuses gives none.
    fn option_words(&self, section: &str, name: &str) -> Option<Vec<String>> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.section == section && entry.name == name)?;
        Some(shlex_split(&entry.value).unwrap_or_default())
    }
}

/// The section name of a header line; a comment may follow the closing bracket.
fn header(line: &str) -> Option<String> {
    let head = line
        .split(['#', ';'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(py_space);
    let inner = head.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.to_owned())
}

/// `name = value` or `name: value`, with `=` first unless the name part holds a colon.
fn split_option(line: &str) -> Option<(String, String)> {
    if let Some((name, value)) = line.split_once('=') {
        if !name.contains(':') {
            return Some((strip(name), strip(value)));
        }
    }
    let (name, value) = line.split_once(':')?;
    Some((strip(name), strip(value)))
}

fn strip(text: &str) -> String {
    text.trim_matches(py_space).to_owned()
}

/// `shlex.split(text)` in posix mode, or `None` where `shlex` raises (an unclosed quote, a trailing
/// backslash).
fn shlex_split(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        // `shlex` separates at space, tab, CR and LF only.
        if matches!(c, ' ' | '\t' | '\r' | '\n') {
            if started {
                words.push(std::mem::take(&mut word));
                started = false;
            }
            continue;
        }
        started = true;
        match c {
            '\\' => word.push(chars.next()?),
            '\'' => single_quoted(&mut chars, &mut word)?,
            '"' => double_quoted(&mut chars, &mut word)?,
            other => word.push(other),
        }
    }
    if started {
        words.push(word);
    }
    Some(words)
}

fn single_quoted(chars: &mut std::str::Chars<'_>, word: &mut String) -> Option<()> {
    loop {
        match chars.next()? {
            '\'' => return Some(()),
            other => word.push(other),
        }
    }
}

/// In double quotes a backslash escapes only `"` and `\`; before any other character it stays.
fn double_quoted(chars: &mut std::str::Chars<'_>, word: &mut String) -> Option<()> {
    loop {
        match chars.next()? {
            '"' => return Some(()),
            '\\' => {
                let next = chars.next()?;
                if next != '"' && next != '\\' {
                    word.push('\\');
                }
                word.push(next);
            }
            other => word.push(other),
        }
    }
}

fn literal(entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| !entry.contains(['*', '?', '[']))
        .filter(|entry| !entry.starts_with('/') && !entry.split('/').any(|part| part == ".."))
        .map(|entry| {
            let kept = entry.strip_prefix("./").unwrap_or(entry);
            kept.trim_end_matches('/').to_owned()
        })
        .filter(|entry| !entry.is_empty() && entry != ".")
        .collect()
}

#[cfg(test)]
#[path = "outside_testpaths_tests.rs"]
mod tests;
