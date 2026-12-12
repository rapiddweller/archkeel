// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind the compiler's input digests to the scanned snapshot before publishing any record.

use std::collections::{BTreeSet, HashMap};

use archkeel_facts::envelope::{
    Evidence, ExcludedSource, FileFact, Input, Provenance, Role, SectionName,
};
use archkeel_facts::identity::module_identity;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::request::TypeScriptRequest;
use archkeel_facts::{GapFact, Record};
use archkeel_snapshot::paths::{join, within};
use archkeel_snapshot::Snapshot;
use archkeel_wire::stream::Head;
use serde::{de::DeserializeOwned, Deserialize};

use crate::imports::Import;
use crate::page_loads::{self, Pages};
use crate::records::{self, Plan};
use crate::runtime::Runtime;
use crate::{compiler, runtime, test_sources};

#[derive(Deserialize)]
struct Measured {
    path: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Source {
    path: String,
    imports: Vec<Import>,
    runtime: Runtime,
}

#[derive(Deserialize)]
struct Position {
    file: String,
    line: i64,
    column: Option<i64>,
    end_line: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Collection,
    Resolution,
}

#[derive(Deserialize)]
struct Problem {
    kind: Kind,
    reason: String,
    at: Option<Position>,
}

#[derive(Deserialize)]
struct Scan {
    files: Vec<Source>,
    installed_sources: Vec<String>,
    gaps: Vec<Problem>,
    pages: Pages,
    bundler: bool,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Output<D> {
    Failure {
        error: String,
        depth: Option<String>,
    },
    Success {
        scan: Scan,
        inputs: Vec<Measured>,
        declarations: D,
    },
}

pub(crate) struct Collected<D> {
    pub head: Head,
    pub plan: Plan,
    pub excluded: Vec<ExcludedSource>,
    pub bundler: bool,
    pub pages: Pages,
    pub runtime: Vec<(String, Runtime)>,
    pub declarations: D,
    pub sources: HashMap<String, Vec<String>>,
}

#[derive(Default)]
struct Inventory {
    code: BTreeSet<String>,
    pages: Vec<String>,
    excluded: BTreeSet<String>,
}

fn installed(snapshot: &mut Snapshot, dir: &str, child: &str) -> bool {
    let manifest = match child {
        "node_modules" | "jspm_packages" => "package.json",
        "bower_components" => "bower.json",
        _ => return false,
    };
    let path = join(dir, manifest);
    snapshot.is_file(&path)
        && snapshot.capture(&path).is_some_and(|bytes| {
            serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&bytes).is_ok()
        })
}

impl Inventory {
    fn inspect(&mut self, path: String, snapshot: &mut Snapshot, request: &TypeScriptRequest) {
        let Some((_, suffix)) = path.rsplit_once('.') else {
            return;
        };
        let lower = suffix.to_ascii_lowercase();
        let suffix = lower.as_str();
        if matches!(suffix, "html" | "htm" | "svg") {
            self.pages.push(path);
        } else if matches!(
            suffix,
            "ts" | "tsx"
                | "cts"
                | "mts"
                | "js"
                | "jsx"
                | "cjs"
                | "mjs"
                | "vue"
                | "svelte"
                | "astro"
                | "mdx"
                | "es6"
        ) {
            if request.excludes_test_sources()
                && (test_sources::is_test_source(&path)
                    || snapshot
                        .real(&path)
                        .is_some_and(|p| test_sources::is_test_source(&p)))
            {
                self.excluded.insert(path);
            } else {
                self.code.insert(path);
            }
        }
    }

    fn from_git(
        snapshot: &mut Snapshot,
        request: &TypeScriptRequest,
        roots: &[String],
        listing: &str,
    ) -> Self {
        let mut inventory = Self::default();
        let roots: BTreeSet<_> = roots.iter().map(std::path::Path::new).collect();
        let selected = |file: &&str| {
            let path = std::path::Path::new(file);
            roots.contains(std::path::Path::new(".")) || path.ancestors().any(|p| roots.contains(p))
        };
        let paths = listing.split_terminator('\0').filter(selected);
        for path in paths {
            if snapshot.is_file(path) {
                inventory.inspect(path.to_owned(), snapshot, request);
            }
        }
        inventory
    }

    fn discover(
        snapshot: &mut Snapshot,
        request: &TypeScriptRequest,
        roots: &[String],
        git: Option<&str>,
    ) -> Self {
        if let Some(listing) = git {
            return Self::from_git(snapshot, request, roots, listing);
        }
        let mut inventory = Self::default();
        let mut seen = BTreeSet::new();
        let mut pending = roots.to_vec();
        while let Some(dir) = pending.pop() {
            if !snapshot.is_dir(&dir) {
                inventory.inspect(dir, snapshot, request);
                continue;
            }
            if !snapshot.real(&dir).is_some_and(|real| seen.insert(real)) {
                continue;
            }
            let (names, dirs) = snapshot.entries(&dir);
            for name in names {
                inventory.inspect(join(&dir, &name), snapshot, request);
            }
            pending.extend(
                dirs.into_iter()
                    .filter(|child| child != ".git" && !installed(snapshot, &dir, child))
                    .map(|child| join(&dir, &child)),
            );
        }
        inventory
    }
}

fn read_input(
    snapshot: &mut Snapshot,
    sources: &mut HashMap<String, Vec<String>>,
    path: &str,
) -> Result<Vec<u8>, String> {
    let bytes = snapshot.read(path).ok_or_else(|| {
        snapshot
            .size_gap(path)
            .unwrap_or_else(|| format!("unavailable TypeScript input: {path}"))
    })?;
    let text = String::from_utf8_lossy(&bytes);
    if matches!(text, std::borrow::Cow::Owned(_)) {
        snapshot
            .problems
            .insert(format!("Invalid UTF-8 in compiler input: {path}"));
    }
    sources.entry(path.to_owned()).or_insert_with(|| {
        text.trim_start_matches('\u{feff}')
            .lines()
            .map(str::to_owned)
            .collect()
    });
    Ok(bytes)
}

fn verify(snapshot: &Snapshot, inputs: Vec<Measured>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for input in inputs {
        if snapshot.input_digest(&input.path) != Some(input.sha256.as_str()) {
            return Err(format!("input_changed: {}", input.path));
        }
        if !seen.insert(input.path) {
            return Err("duplicate TypeScript input".to_owned());
        }
    }
    Ok(())
}

fn positioned(
    problem: Problem,
    namespace: &str,
    sources: &HashMap<String, Vec<String>>,
    plan: &mut Plan,
) -> Result<(), String> {
    let Some(at) = problem.at else {
        if matches!(problem.kind, Kind::Resolution) {
            let fact = GapFact::resolution(&problem.reason, "");
            plan.gaps
                .push(Record::unknown_gap(&problem.reason, None, "", fact).1);
        } else {
            plan.problem(&problem.reason);
        }
        return Ok(());
    };
    let module = module_identity(namespace, &at.file)
        .map_err(|_| format!("invalid module path: {}", at.file))?;
    let lines = sources.get(&at.file).ok_or("unmeasured diagnostic")?;
    let excerpt = usize::try_from(at.line - 1)
        .ok()
        .and_then(|n| lines.get(n))
        .map_or("", String::as_str);
    let row = Evidence::at(
        &at.file,
        at.line,
        at.end_line.unwrap_or(at.line),
        at.column.unwrap_or(0),
        excerpt.trim(),
    );
    let fact = match problem.kind {
        Kind::Collection => GapFact::collection(&problem.reason, &module),
        Kind::Resolution => GapFact::resolution(&problem.reason, &module),
    };
    plan.gaps
        .push(Record::unknown_gap(&problem.reason, Some(row.id.as_str()), &module, fact).1);
    plan.evidence.push(row);
    Ok(())
}

fn observe<D: DeserializeOwned>(
    request: &TypeScriptRequest,
    snapshot: &mut Snapshot,
    paths: &Inventory,
    sources: &mut HashMap<String, Vec<String>>,
    roots: &[String],
    exports: bool,
    inventory: Option<&str>,
) -> Result<(Scan, D), String> {
    let page_inputs =
        page_loads::page_inputs(snapshot, &paths.pages, request.resolver.assembly.as_ref());
    let scope = serde_json::to_vec(&serde_json::json!({
        "roots":roots,"tests":request.resolver.test_sources.as_deref().unwrap_or_default(),
        "excluded":paths.excluded,"snapshot":true,"page_inputs":page_inputs,
        "assembly":request.resolver.assembly,"bundler":request.resolver.bundler,
        "depth":archkeel_snapshot::work::depth_limit(),
    }))
    .map_err(|e| e.to_string())?;
    let prefix = if inventory.is_some() {
        "TypeScript code index requires the compiler"
    } else {
        "TypeScript analysis requires the compiler"
    };
    let bytes = compiler::run(request, &scope, exports, inventory, |path| {
        read_input(snapshot, sources, path)
    })
    .map_err(|e| format!("{prefix}: {e}"))?;
    match serde_json::from_slice(&bytes)
        .map_err(|e| format!("{prefix}: invalid provider output: {e}"))?
    {
        Output::Success {
            scan,
            inputs,
            declarations,
        } => {
            verify(snapshot, inputs)?;
            Ok((scan, declarations))
        }
        Output::Failure { error, depth } => {
            if let Some(path) = depth {
                archkeel_snapshot::work::refuse_depth(&path);
                return Err(format!("parse_work_limit: {path}"));
            }
            Err(format!("{prefix}: {error}"))
        }
    }
}

pub(crate) fn gather<D: DeserializeOwned>(
    request: &TypeScriptRequest,
    provenance: Provenance,
    exports: bool,
    inventory: Option<&str>,
) -> Result<Collected<D>, String> {
    let mut snapshot = Snapshot::new(&request.snapshot.root);
    let roots: Vec<_> = request
        .scope
        .roots
        .iter()
        .map(|root| join(".", root))
        .collect();
    let mut paths = Inventory::discover(&mut snapshot, request, &roots, inventory);
    let mut sources = HashMap::new();
    let (scan, declarations) = observe(
        request,
        &mut snapshot,
        &paths,
        &mut sources,
        &roots,
        exports,
        inventory,
    )?;
    if !sources.contains_key(&request.resolver.tsconfig) || scan.files.is_empty() {
        return Err("missing TypeScript project evidence".to_owned());
    }
    let namespace = &request.scope.namespace;
    let mut plan = Plan::default();
    let mut files = Vec::new();
    let mut targets = Vec::new();
    let mut runtime = Vec::new();
    for file in scan.files {
        let path = &file.path;
        if !roots.iter().any(|root| within(root, path)) || paths.excluded.contains(path) {
            return Err(format!("invalid TypeScript source: {path}"));
        }
        let lines = sources
            .get(path)
            .ok_or_else(|| format!("missing compiler input: {path}"))?;
        paths.code.remove(path);
        snapshot.select(path);
        let module =
            module_identity(namespace, path).map_err(|_| format!("invalid module path: {path}"))?;
        let first = lines.first().map_or("", |s| s.trim_end());
        let line = i64::from(!first.is_empty());
        let row = Evidence::at(path, line, line, 0, first);
        files.push(FileFact::of(
            (path, &module),
            lines.iter().all(|l| l.trim().is_empty()),
            row.id.as_str().to_owned(),
        ));
        plan.evidence.push(row);
        for import in file.imports {
            import.record(namespace, path, &module, &mut plan, &mut targets)?;
        }
        if scan.pages.standalone(path) {
            runtime::record_effects(
                &file.runtime.effects,
                &module,
                &mut plan.evidence,
                &mut plan.gaps,
            );
            runtime.push((module, file.runtime));
        }
    }
    scan.pages
        .record_effects(namespace, &mut plan.evidence, &mut plan.gaps);
    for gap in scan.gaps {
        positioned(gap, namespace, &sources, &mut plan)?;
    }
    paths.code.extend(scan.installed_sources);
    unselected(paths.code, &mut plan);
    for reason in &snapshot.problems {
        plan.problem(reason);
    }
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    plan.selected_files = files.iter().map(|f| f.rel_path.clone()).collect();
    let mut features = records::NATIVE_IMPORTS.to_vec();
    if scan.bundler {
        features.push("bundler-mode-v1");
    }
    let head = Head {
        provenance,
        git_head: request.snapshot.git_head.clone(),
        dirty: serde_json::to_value(&request.snapshot.dirty).map_err(|e| e.to_string())?,
        scope: roots
            .into_iter()
            .map(|root| {
                if snapshot.is_dir(&root) {
                    format!("{root}/**")
                } else {
                    root
                }
            })
            .collect(),
        sections: vec![
            SectionName::Imports.as_str(),
            SectionName::Unknowns.as_str(),
        ],
        features,
        constructs: Vec::new(),
        inputs: snapshot.inputs(|path, digest, selected| Input {
            path: path.to_owned(),
            digest: digest.to_owned(),
            role: Role::of_read(selected),
        }),
        source_digest: None,
        files,
        imports: targets,
        validation: records::validation(),
    };
    let excluded = paths
        .excluded
        .into_iter()
        .map(|path| ExcludedSource {
            module: module_identity(namespace, &path).ok().map(ModuleName::new),
            path,
        })
        .collect();
    Ok(Collected {
        head,
        plan,
        excluded,
        bundler: scan.bundler,
        pages: scan.pages,
        runtime,
        declarations,
        sources,
    })
}

fn unselected(code: BTreeSet<String>, plan: &mut Plan) {
    for path in code {
        let kind = match path.rsplit_once('.').map(|(_, suffix)| suffix) {
            Some("vue") => Some("Vue single-file components"),
            Some("svelte") => Some("Svelte components"),
            Some("astro") => Some("Astro components"),
            Some("mdx") => Some("MDX documents"),
            Some("es6") => Some(".es6 script suffix"),
            _ => None,
        };
        if let Some(kind) = kind {
            plan.problem(&format!(
                "The TypeScript profile does not read {kind}: {path}"
            ));
        } else {
            plan.problem(&format!(
                "Source file under the scan roots is not selected by the TSConfig: {path}"
            ));
        }
    }
}

#[cfg(test)]
#[path = "collect_tests.rs"]
pub(crate) mod tests;
