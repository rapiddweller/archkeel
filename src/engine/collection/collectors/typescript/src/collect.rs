// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind the compiler's input digests to the scanned source tree before publishing any record.

use std::collections::{BTreeSet, HashMap};

use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::envelope::{
    Evidence, ExcludedSource, FileFact, Input, Provenance, ResolutionFeature, Role, SectionName,
};
use archkeel_facts::identity::module_identity;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::request::TypeScriptRequest;
use archkeel_facts::{GapFact, Record};
use archkeel_source::paths::{join, within};
use archkeel_source::{ReadScope, SourceTree};
use archkeel_wire::stream::Head;

use crate::page_loads::{self, Pages};
use crate::records::{self, Plan};
use crate::runtime::Runtime;
use crate::{compiler, runtime, test_sources};
use compiler::{Input as Measured, Problem, ProblemKind as Kind, Scan};

pub(crate) struct Collected {
    pub head: Head,
    pub plan: Plan,
    pub excluded: Vec<ExcludedSource>,
    pub bundler: bool,
    pub pages: Pages,
    pub runtime: Vec<(String, Runtime)>,
    pub declarations: compiler::Document,
    pub sources: HashMap<String, Vec<String>>,
}

#[derive(Default)]
struct Inventory {
    code: BTreeSet<String>,
    tests: BTreeSet<String>,
    pages: Vec<String>,
    excluded: BTreeSet<String>,
}

/// The directory of the installed packages.
const PACKAGES: &str = "node_modules";

fn installed(source_tree: &mut SourceTree, dir: &str, child: &str) -> bool {
    let manifest = match child {
        PACKAGES | "jspm_packages" => "package.json",
        "bower_components" => "bower.json",
        _ => return false,
    };
    let path = join(dir, manifest);
    source_tree.is_file(&path)
        && source_tree.capture(&path).is_some_and(|bytes| {
            serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&bytes).is_ok()
        })
}

pub(super) fn source_suffix(extension: &str) -> bool {
    include_str!("../../../../../../data/archkeel-source-suffixes.txt")
        .lines()
        .any(|row| row.strip_prefix("typescript .") == Some(extension))
}

/// Whether a source file, or a directory of them, can be behind a link with this name.
fn can_hold_sources(link: &str) -> bool {
    let extension = std::path::Path::new(link).extension();
    extension.is_none_or(|found| found.to_str().is_some_and(source_suffix))
}

impl Inventory {
    fn inspect(&mut self, path: String, source_tree: &mut SourceTree, request: &TypeScriptRequest) {
        let Some((_, suffix)) = path.rsplit_once('.') else {
            return;
        };
        let lower = suffix.to_ascii_lowercase();
        let suffix = lower.as_str();
        if matches!(suffix, "html" | "htm" | "svg") {
            self.pages.push(path);
        } else if source_suffix(suffix)
            || matches!(suffix, "vue" | "svelte" | "astro" | "mdx" | "es6")
        {
            let test = test_sources::is_test_source(&path)
                || source_tree
                    .real(&path)
                    .is_some_and(|p| test_sources::is_test_source(&p));
            if test && request.excludes_test_sources() {
                self.excluded.insert(path);
                return;
            }
            if test {
                self.tests.insert(path.clone());
            }
            self.code.insert(path);
        }
    }

    fn discover(
        source_tree: &mut SourceTree,
        request: &TypeScriptRequest,
        roots: &[String],
    ) -> Self {
        let mut inventory = Self::default();
        let mut seen = BTreeSet::new();
        let mut pending = roots.to_vec();
        while let Some(dir) = pending.pop() {
            if !source_tree.is_dir(&dir) {
                inventory.inspect(dir, source_tree, request);
                continue;
            }
            if !source_tree.real(&dir).is_some_and(|real| seen.insert(real)) {
                continue;
            }
            let (names, dirs) = source_tree.entries(&dir);
            for name in names {
                inventory.inspect(join(&dir, &name), source_tree, request);
            }
            pending.extend(
                dirs.into_iter()
                    .filter(|child| child != ".git" && !installed(source_tree, &dir, child))
                    .map(|child| join(&dir, &child)),
            );
        }
        inventory
    }
}

fn read_input(
    source_tree: &mut SourceTree,
    sources: &mut HashMap<String, Vec<String>>,
    path: &str,
) -> Result<(), String> {
    let bytes = source_tree.read(path).ok_or_else(|| {
        source_tree
            .size_gap(path)
            .unwrap_or_else(|| format!("unavailable TypeScript input: {path}"))
    })?;
    let text = String::from_utf8_lossy(&bytes);
    if matches!(text, std::borrow::Cow::Owned(_)) {
        source_tree
            .problems
            .insert(format!("Invalid UTF-8 in compiler input: {path}"));
    }
    sources.entry(path.to_owned()).or_insert_with(|| {
        text.trim_start_matches('\u{feff}')
            .lines()
            .map(str::to_owned)
            .collect()
    });
    Ok(())
}

fn verify(
    source_tree: &mut SourceTree,
    sources: &mut HashMap<String, Vec<String>>,
    inputs: Vec<Measured>,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for input in inputs {
        read_input(source_tree, sources, &input.path)?;
        if source_tree.input_digest(&input.path) != Some(input.sha256.as_str()) {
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
    let col = crate::records::utf16_col_to_byte(excerpt, at.column);
    let row = Evidence::diagnostic(&at.file, at.line, at.end_line, at.column, excerpt, col);
    let mut fact = match problem.kind {
        Kind::Collection => GapFact::collection(&problem.reason, &module),
        Kind::Resolution => GapFact::resolution(&problem.reason, &module),
    };
    if let GapFact::SourceResolutionGap(data) = &mut fact {
        data.message = problem.detail;
    }
    plan.gaps
        .push(Record::unknown_gap(&problem.reason, Some(row.id.as_str()), &module, fact).1);
    plan.evidence.push(row);
    Ok(())
}

fn observe(
    request: &TypeScriptRequest,
    source_tree: &mut SourceTree,
    paths: &Inventory,
    sources: &mut HashMap<String, Vec<String>>,
    roots: &[String],
    mode: compiler::Mode,
    read_scope: ReadScope,
) -> Result<(Scan, compiler::Document), CollectorFailure> {
    let page_inputs = page_loads::page_inputs(
        source_tree,
        &paths.pages,
        request.resolver.assembly.as_ref(),
    );
    let scope = compiler::Scope {
        roots: roots.to_vec(),
        tests: request.resolver.test_sources.clone().unwrap_or_default(),
        excluded: paths.excluded.clone(),
        page_inputs,
        assembly: request.resolver.assembly.clone(),
        bundler: request.resolver.bundler,
    };
    let compiler::Output {
        scan,
        inputs,
        declarations,
    } = compiler::run(request, scope, mode, read_scope)?;
    verify(source_tree, sources, inputs)?;
    Ok((scan, declarations))
}

pub(crate) fn gather(
    request: &TypeScriptRequest,
    provenance: Provenance,
    mode: compiler::Mode,
    read_scope: ReadScope,
) -> Result<Collected, CollectorFailure> {
    let mut source_tree = SourceTree::scoped(&request.source.root, read_scope.clone());
    let roots: Vec<_> = request
        .scope
        .roots
        .iter()
        .map(|root| join(".", root))
        .collect();
    let mut paths = Inventory::discover(&mut source_tree, request, &roots);
    let mut sources = HashMap::new();
    let (scan, declarations) = observe(
        request,
        &mut source_tree,
        &paths,
        &mut sources,
        &roots,
        mode,
        read_scope,
    )?;
    if !sources.contains_key(&request.resolver.tsconfig) || scan.files.is_empty() {
        return Err("missing TypeScript project evidence".to_owned().into());
    }
    let namespace = &request.scope.namespace;
    let mut plan = Plan::default();
    let mut files = Vec::new();
    let mut targets = Vec::new();
    let mut runtime = Vec::new();
    for file in scan.files {
        let path = &file.path;
        if !roots.iter().any(|root| within(root, path)) || paths.excluded.contains(path) {
            return Err(format!("invalid TypeScript source: {path}").into());
        }
        let lines = sources
            .get(path)
            .ok_or_else(|| format!("missing compiler input: {path}"))?;
        let listed = paths.code.remove(path);
        source_tree.select(path);
        let module =
            module_identity(namespace, path).map_err(|_| format!("invalid module path: {path}"))?;
        let first = lines.first().map_or("", |s| s.trim_end());
        let line = i64::from(!first.is_empty());
        let row = Evidence::diagnostic(path, line, line, 0, first, 0);
        files.push(FileFact::of(
            (path, &module),
            lines.iter().all(|l| l.trim().is_empty()),
            listed.then(|| paths.tests.contains(path)),
            row.id.as_str().to_owned(),
            archkeel_facts::envelope::Publication::ImportsOnly,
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
    paths
        .code
        .retain(|path| !scan.external_files.contains(path));
    unselected(&paths.code, &scan.installed_sources, &mut plan);
    for link in source_tree.unlisted().union(source_tree.refused()) {
        if !link.split('/').any(|part| part == PACKAGES) && can_hold_sources(link) {
            plan.problem(&format!(
                "The target of the link {link} is not in the Git inventory (missing, ignored by Git, or outside the repository)"
            ));
        }
    }
    for reason in &source_tree.problems {
        plan.problem(reason);
    }
    source_tree.measure_files(&mut files);
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    plan.selected_files = files.iter().map(|f| f.rel_path.clone()).collect();
    let mut features = records::native_imports().to_vec();
    if scan.bundler {
        features.push(ResolutionFeature::BundlerMode.as_str());
    }
    let head = Head {
        provenance,
        git_head: request.source.git_head.clone(),
        dirty: serde_json::to_value(&request.source.dirty).map_err(|e| e.to_string())?,
        scope: roots
            .into_iter()
            .map(|root| {
                if source_tree.is_dir(&root) {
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
        inputs: source_tree.inputs(|path, digest, selected| Input {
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

fn unselected(code: &BTreeSet<String>, installed: &BTreeSet<String>, plan: &mut Plan) {
    for path in code.union(installed) {
        if installed.contains(path) {
            plan.problem(&format!(
                "Installed TypeScript input under the scan roots is outside project modules: {path}"
            ));
            continue;
        }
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
#[path = "../tests/unit/collect_tests.rs"]
pub(crate) mod tests;
