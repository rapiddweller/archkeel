// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module tree of each crate: from the file of a target, through each `mod name;`.
//!
//! `syn` parses a file, not a crate, so the walk follows the `mod` declarations itself. A file
//! that is in no tree is not guessed to belong to a crate: the caller reports it as UNKNOWN.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::nesting::{too_deep, MAX_NESTING};
use crate::paths::normalize;
use crate::scan::{Child, Scan};
use crate::site::Site;
use crate::source::read_text;
use crate::test_scope::in_test_directory;
use crate::workspace::{Crate, Problem, Root, Workspace};
use archkeel_source::paths::{dirname, join};
use archkeel_source::SourceTree;

/// One file of a module tree, read and scanned.
pub(crate) struct Module {
    pub rel: String,
    pub module: String,
    pub crate_index: usize,
    /// The root module of the target whose tree holds the file: the library, a binary or the
    /// build script of the package. Each target is a crate of its own (AD-622).
    pub target: String,
    /// A selected file is a child of this module.
    pub has_children: bool,
    /// The first line of the file, trimmed at its end: the evidence of the file.
    pub first_line: String,
    pub blank: bool,
    pub scan: Scan,
    /// A `cfg` or another attribute on the `mod` declaration of the file, of an enclosing inline
    /// module, of an ancestor file or inside the file may remove the module (AD-383).
    pub gated: bool,
    pub gates: Option<Vec<String>>,
    /// Only the test build has the module. A code index reads it as code.
    pub test_build: bool,
}

impl Module {
    /// The file of a crate or an enclosing module belongs to its own module package.
    pub(crate) fn package(&self) -> &str {
        if self.module == self.target
            || self.rel.rsplit('/').next() == Some("mod.rs")
            || self.has_children
        {
            &self.module
        } else {
            self.module
                .rsplit_once('.')
                .map_or("", |(parent, _)| parent)
        }
    }
}

/// The written `mod` lines that reach a file: the file of each line and `Child::starts`.
pub(crate) type Declared = BTreeMap<String, Vec<(String, Vec<(i64, i64)>)>>;

pub(crate) struct Walked {
    pub modules: Vec<Module>,
    /// Navigation must use the same bytes as the syntax scan.
    pub navigation_files: BTreeMap<String, Result<String, String>>,
    pub problems: Vec<Problem>,
    /// Source positions of module load problems for matching compiler coverage.
    pub missing_modules: BTreeMap<usize, Site>,
    pub declared: Declared,
    /// The files that no module tree reaches are those of `files` that are not here.
    pub claimed: BTreeSet<String>,
    /// Files read for `mod x;` declarations but excluded from the checked scope.
    pub tests: BTreeSet<String>,
    /// The module ids that the walk gave out.
    names: BTreeSet<String>,
    exclude_tests: bool,
    code_index: bool,
}

impl Walked {
    /// Whether the request leaves this file out as test scope.
    pub(crate) fn is_excluded(&self, rel: &str) -> bool {
        self.tests.contains(rel) || (self.exclude_tests && in_test_directory(rel))
    }
}

/// A file that waits for its scan.
struct Pending {
    rel: String,
    module: String,
    /// The directory where the `mod` declarations of this file look for their files.
    owner: String,
    /// How many modules lie between this file and the root of its target.
    depth: usize,
    /// The file is outside the checked test scope.
    test: bool,
    /// The module may be removed in some configuration (AD-383).
    gated: bool,
    gates: Option<Vec<String>>,
    test_build: bool,
}

/// The deepest module that the walk reads. A name holds the whole path, so the reply grows with
/// the square of the depth; the deepest module of the `uv` corpus has depth 4.
const MAX_MODULE_DEPTH: usize = 64;

#[cfg(test)]
pub(crate) fn walk(source: &mut SourceTree, workspace: &Workspace, exclude_tests: bool) -> Walked {
    walk_sources(source, workspace, exclude_tests, false, &BTreeMap::new())
}

pub(crate) fn walk_sources(
    source: &mut SourceTree,
    workspace: &Workspace,
    exclude_tests: bool,
    code_index: bool,
    test_features: &BTreeMap<String, BTreeSet<String>>,
) -> Walked {
    let mut walked = Walked {
        modules: Vec::new(),
        navigation_files: BTreeMap::new(),
        problems: Vec::new(),
        missing_modules: BTreeMap::new(),
        declared: Declared::new(),
        claimed: BTreeSet::new(),
        tests: BTreeSet::new(),
        names: BTreeSet::new(),
        exclude_tests,
        code_index,
    };
    // A crate walks the files of its own directory first. A file that another crate names, such
    // as a shared build script, then belongs to the crate that holds it and is walked once.
    for inside in [true, false] {
        for (index, krate) in workspace.crates.iter().enumerate() {
            let checked = test_features.get(&krate.dir);
            if inside
                && exclude_tests
                && !code_index
                && krate.manifest.declares_test_features
                && checked.is_none()
            {
                let file = join(&krate.dir, "Cargo.toml");
                let reason = format!("Missing production proof for package.metadata.archkeel.test-features in {file}");
                walked.problems.push(Problem { file, reason });
            }
            for root in krate
                .roots
                .iter()
                .filter(|root| krate.holds(root) == inside)
            {
                walked.start(source, index, krate, root, checked);
            }
        }
    }
    walked.claimed.extend(walked.tests.iter().cloned());
    let mut parents = BTreeSet::new();
    for module in &walked.modules {
        let mut name = module.module.as_str();
        while let Some((parent, _)) = name.rsplit_once('.') {
            parents.insert(parent.to_owned());
            name = parent;
        }
    }
    for module in &mut walked.modules {
        module.has_children = parents.contains(&module.module);
    }
    walked
}

impl Walked {
    fn start(
        &mut self,
        source: &mut SourceTree,
        index: usize,
        krate: &Crate,
        root: &Root,
        test_features: Option<&BTreeSet<String>>,
    ) {
        if !self.claimed.insert(root.rel.clone()) {
            let reason = format!("The file {} is the file of two crates", root.rel);
            self.both(&reason, &root.rel, &join(&krate.dir, "Cargo.toml"));
            return;
        }
        self.names.insert(root.module.clone());
        self.tests.remove(&root.rel);
        if self.exclude_tests && !root.test && in_test_directory(&root.rel) {
            self.hidden(&root.rel, &root.rel);
        }
        let first = Pending {
            rel: root.rel.clone(),
            module: root.module.clone(),
            owner: dirname(&root.rel).to_owned(),
            depth: 0,
            test: self.exclude_tests && (root.test || in_test_directory(&root.rel)),
            gated: false,
            gates: Some(Vec::new()),
            test_build: false,
        };
        self.crate_tree(source, (index, &root.module), krate, first, test_features);
    }

    /// A module id that no other file has. Rust refuses two modules of one name in one parent,
    /// unless `cfg` leaves one of them out: so a second file for the same id is a cfg alternative
    /// and keeps its own file and edges under a suffixed id. The caller records a gap, because a
    /// path to the id names only the first file.
    fn distinct(&mut self, module: String) -> String {
        let mut chosen = module.clone();
        let mut number = 2;
        while !self.names.insert(chosen.clone()) {
            chosen = format!("{module}_alt{number}");
            number += 1;
        }
        chosen
    }

    /// A gap on the file that two owners load and on the file of the second owner, so that the
    /// first owner is UNKNOWN as well as the second.
    fn both(&mut self, reason: &str, shared: &str, second: &str) {
        for file in [shared, second] {
            self.problems.push(Problem {
                reason: reason.to_owned(),
                file: file.to_owned(),
            });
        }
    }

    fn crate_tree(
        &mut self,
        source: &mut SourceTree,
        (index, target): (usize, &str),
        krate: &Crate,
        first: Pending,
        test_features: Option<&BTreeSet<String>>,
    ) {
        let mut queue = VecDeque::from([first]);
        while let Some(mut file) = queue.pop_front() {
            if file.test && file.depth > 0 && self.claimed.contains(&file.rel) {
                continue;
            }
            let Some(text) = self.read(source, &file) else {
                continue;
            };
            let scanned = self.scanned(&file, &text, test_features);
            file.test |= scanned.test_only;
            file.gated |= scanned.gated_file;
            file.test_build |= scanned.test_build;
            if scanned.gated_file {
                file.gates = None;
            }
            for child in &scanned.children {
                self.child(source, krate, &file, child, &mut queue);
            }
            if file.test {
                self.tests.insert(file.rel);
                continue;
            }
            let first = text.split('\n').next().unwrap_or("");
            self.modules.push(Module {
                rel: file.rel.clone(),
                module: file.module,
                crate_index: index,
                target: target.to_owned(),
                has_children: false,
                first_line: first.trim_end().to_owned(),
                blank: text.trim().is_empty(),
                scan: scanned,
                gated: file.gated,
                gates: file.gates,
                test_build: file.test_build,
            });
            if self.code_index {
                self.navigation_files.insert(file.rel, Ok(text));
            }
        }
    }

    /// Whether the file of a child is test scope under this request. A production module in a test
    /// directory is test scope too, and a gap.
    fn test_scope(&mut self, parent: &Pending, child: &Child, rel: &str) -> bool {
        let scoped = parent.test || child.test;
        let directory = in_test_directory(rel);
        if self.exclude_tests && directory && !scoped {
            self.hidden(rel, &parent.rel);
        }
        scoped || (self.exclude_tests && directory)
    }

    /// A production file in a test directory leaves the reply, because the host refuses a reply that
    /// selects a test source by its path. That must not be silent: its facts are missing.
    fn hidden(&mut self, rel: &str, file: &str) {
        let reason = format!(
            "Production source is in a test directory and the request excludes tests: {rel}"
        );
        self.problems.push(Problem {
            reason,
            file: file.to_owned(),
        });
    }

    /// The text of a file. A test file that cannot be read is out of scope, so it is no problem.
    fn read(&mut self, source: &mut SourceTree, file: &Pending) -> Option<String> {
        match read_text(source, &file.rel) {
            Ok(text) => {
                if !file.test {
                    source.select(&file.rel);
                }
                Some(text)
            }
            Err(_) if file.test => None,
            Err(reason) => {
                if self.code_index {
                    self.navigation_files
                        .insert(file.rel.clone(), Err(reason.clone()));
                }
                let file = file.rel.clone();
                self.problems.push(Problem { reason, file });
                None
            }
        }
    }

    /// The scan of one file. A file that is too deep or has a syntax error gives no facts.
    fn scanned(
        &mut self,
        file: &Pending,
        text: &str,
        test_features: Option<&BTreeSet<String>>,
    ) -> Scan {
        let failure = if too_deep(text) {
            Some(format!(
                "Brackets nest deeper than {MAX_NESTING} in {}",
                file.rel
            ))
        } else {
            let production = self.exclude_tests && !file.test;
            match crate::scan::scan_sources(
                text,
                crate::attrs::Scope::new(production, self.code_index, test_features),
            ) {
                Ok(scanned) => return scanned,
                Err(error) => Some(format!("Syntax error in {}: {error}", file.rel)),
            }
        };
        if let Some(reason) = failure.filter(|_| !file.test) {
            self.problems.push(Problem {
                reason,
                file: file.rel.clone(),
            });
        }
        Scan::default()
    }

    fn child(
        &mut self,
        source: &mut SourceTree,
        krate: &Crate,
        parent: &Pending,
        child: &Child,
        queue: &mut VecDeque<Pending>,
    ) {
        let name = child.name.trim_start_matches("r#");
        let found = locate(source, parent, child, name);
        let (rel, path_loaded) = match found {
            Ok(found) => found,
            Err(reason) => {
                let out_of_scope = !self.code_index && (parent.test || child.test);
                if !out_of_scope {
                    let file = parent.rel.clone();
                    self.missing_modules
                        .insert(self.problems.len(), child.gate_site.clone());
                    self.problems.push(Problem { reason, file });
                }
                return;
            }
        };
        if path_loaded && !krate.contains(&rel) {
            let reason = format!("A path attribute leaves the crate directory: {rel}");
            self.both(&reason, &rel, &parent.rel);
            return;
        }
        let test = self.test_scope(parent, child, &rel);
        if !test {
            let line = (parent.rel.clone(), child.starts.clone());
            self.declared.entry(rel.clone()).or_default().push(line);
        }
        // A test declaration cannot reserve the file or module name of a production alternative.
        if test {
            if self.claimed.contains(&rel) || !self.tests.insert(rel.clone()) {
                return;
            }
        } else if !self.claimed.insert(rel.clone()) {
            let reason = format!("The file {rel} is the file of two modules");
            self.both(&reason, &rel, &parent.rel);
            return;
        } else {
            self.tests.remove(&rel);
        }
        let depth = parent.depth + 1 + child.inline.len();
        if depth > MAX_MODULE_DEPTH {
            let reason = format!("Modules nest deeper than {MAX_MODULE_DEPTH} levels: {rel}");
            self.problems.push(Problem {
                reason,
                file: parent.rel.clone(),
            });
            return;
        }
        let mut module = parent.module.clone();
        for part in child.inline.iter().map(String::as_str).chain([name]) {
            module = format!("{module}.{}", part.trim_start_matches("r#"));
        }
        let module = if test {
            module
        } else {
            let distinct = self.distinct(module.clone());
            if distinct != module {
                let reason = format!("Two mod declarations give the module name {module}: a path to it names one of them");
                self.both(&reason, &rel, &parent.rel);
            }
            distinct
        };
        // A file that a `path` attribute loads owns its directory, as a `mod.rs` does.
        let mod_rs = path_loaded || rel.ends_with("/mod.rs") || rel == "mod.rs";
        let stem = rel.rsplit('/').next().unwrap_or("").trim_end_matches(".rs");
        let owner = if mod_rs {
            dirname(&rel).to_owned()
        } else {
            join(dirname(&rel), stem)
        };
        queue.push_back(Pending {
            rel,
            module,
            owner,
            depth,
            test,
            gated: parent.gated || child.gated,
            test_build: parent.test_build || child.test_build,
            gates: parent
                .gates
                .as_ref()
                .zip(child.gates.as_ref())
                .map(|(outer, inner)| {
                    let mut gates = outer.clone();
                    gates.extend(inner.iter().cloned());
                    gates
                }),
        });
    }
}

/// The file of `mod name;` and whether a `path` attribute chose it.
fn locate(
    source: &mut SourceTree,
    parent: &Pending,
    child: &Child,
    name: &str,
) -> Result<(String, bool), String> {
    let nested = child
        .inline
        .iter()
        .map(|part| part.trim_start_matches("r#"))
        .collect::<Vec<_>>()
        .join("/");
    if let Some(path) = &child.path {
        let base = join(dirname(&parent.rel), &nested);
        let rel = normalize(&join(&base, path))
            .filter(|rel| source.is_file(rel))
            .ok_or_else(|| {
                format!(
                    "Module file not found: {path} (mod {name} in {})",
                    parent.rel
                )
            })?;
        return Ok((rel, true));
    }
    let base = join(&parent.owner, &nested);
    let flat = normalize(&join(&base, &format!("{name}.rs")));
    let folder = normalize(&join(&base, &format!("{name}/mod.rs")));
    match (
        flat.filter(|rel| source.is_file(rel)),
        folder.filter(|rel| source.is_file(rel)),
    ) {
        (Some(rel), None) | (None, Some(rel)) => Ok((rel, false)),
        (Some(_), Some(_)) => Err(format!(
            "Module file is ambiguous: mod {name} in {}",
            parent.rel
        )),
        (None, None) => Err(format!(
            "Module file not found: mod {name} in {}",
            parent.rel
        )),
    }
}

#[cfg(test)]
#[path = "../tests/unit/tree_tests.rs"]
mod tests;
