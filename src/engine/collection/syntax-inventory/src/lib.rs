// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish file-backed declarations for explicit syntax profiles. A file module
//! describes the path under its root. It does not assert a JVM package or export.
mod calls;
mod declaration;
mod evidence;
mod imports;
mod layout;
mod symbols;
mod written;

pub use calls::{CallAnswer, CallAnswers};
pub use declaration::Declaration;
pub use layout::{is_release_source, is_test_source};

use archkeel_facts::envelope::validation::{InterfaceNeed, Registered};
use archkeel_facts::envelope::{
    CollectorFailure, ExcludedSource, Input, LimitSupport, ProfileLimits, Provenance, Reply, Role,
    SectionName, Validation,
};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::language::ImportEvidence;
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{Request, Scope, SyntaxSettings};
use archkeel_facts::{CallFact, GapFact, ImportFact, SymbolFact};
use archkeel_source::{ReadScope, SourceTree};
use archkeel_wire::stream::{Head, SectionSink, Tail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// Read the selected files and bind the parser evidence to their digests.
pub fn collect<R: SyntaxSettings>(
    request: Request<R>,
    candidates: Vec<String>,
    excluded: &[String],
    inventory: Option<Arc<BTreeSet<String>>>,
    parse: impl Fn(&str) -> Result<Vec<Declaration>, String>,
) -> Result<Reply, CollectorFailure> {
    let mut replies = collect_parts(
        vec![(request, excluded)],
        candidates,
        inventory,
        parse,
        |_| None,
    )?;
    replies
        .pop()
        .ok_or_else(|| "missing syntax inventory".to_owned().into())
}

fn unreadable_or_link_gap(
    tree: &SourceTree,
    path: &str,
    module: &str,
) -> Result<archkeel_facts::Record<GapFact>, CollectorFailure> {
    if !tree.unlisted().contains(path) && !tree.refused().contains(path) {
        return Err(format!("cannot read {path}").into());
    }
    let reason =
        format!("Source link target is missing, ignored by Git, or outside the repository: {path}");
    let fact = GapFact::collection(&reason, module);
    Ok(archkeel_facts::Record::unknown_gap(&reason, None, module, fact).1)
}

/// Read each selected file once. Check the declaration scope before binding each part. For a code
/// index, `resolve` gets the text of each selected file of every part by its path.
pub fn collect_parts<R: SyntaxSettings>(
    requests: Vec<(Request<R>, &[String])>,
    candidates: Vec<String>,
    inventory: Option<Arc<BTreeSet<String>>>,
    parse: impl Fn(&str) -> Result<Vec<Declaration>, String>,
    resolve: impl FnOnce(BTreeMap<String, String>) -> Option<CallAnswers>,
) -> Result<Vec<Reply>, CollectorFailure> {
    let source = &requests
        .first()
        .ok_or_else(|| "empty syntax scope".to_owned())?
        .0
        .source;
    SourceTree::open_root(&source.root)?;
    let scope = inventory.map_or(ReadScope::Whole, ReadScope::Inventory);
    let mut tree = SourceTree::scoped(&source.root, scope);
    let mut names = imports::Names::default();
    let mut digests = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut inventories = Vec::with_capacity(requests.len());
    let extension = R::extension().ok_or_else(|| {
        CollectorFailure::Project(format!(
            "{} needs exactly one source extension",
            R::profile().as_str()
        ))
    })?;
    let suffix = format!(".{extension}");
    let (files, others): (Vec<String>, Vec<String>) = candidates
        .into_iter()
        .partition(|name| name.ends_with(&suffix));
    for (index, (request, excluded)) in requests.iter().enumerate() {
        if request.source != *source {
            return Err("syntax parts name different snapshots".to_owned().into());
        }
        let mut inventory = symbols::Inventory {
            calls: request.resolver.code_index().then(Vec::new),
            ..Default::default()
        };
        let (selection, mut dropped) = selected(&files, &request.scope, excluded)?;
        dropped.extend(other_language(&others, &request.scope, excluded));
        inventory.excluded = dropped;
        if selection.is_empty() {
            return Err(CollectorFailure::Project(format!(
                "no {suffix} files in the requested roots"
            )));
        }
        for (path, module, test) in selection {
            if digests.contains_key(path) {
                return Err(format!("overlapping syntax parts at {path}").into());
            }
            let Some(bytes) = tree.read(path) else {
                inventory
                    .gaps
                    .push(unreadable_or_link_gap(&tree, path, &module)?);
                continue;
            };
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| CollectorFailure::Project(format!("invalid UTF-8 in {path}")))?;
            inventory.add(path, &module, text, parse(text)?, test, &mut names)?;
            if inventory.calls.is_some() {
                sources.insert(path.to_owned(), text.to_owned());
            }
            let digest = tree
                .input_digest(path)
                .ok_or_else(|| format!("missing digest for {path}"))?;
            digests.insert(path, (index, digest.to_owned()));
        }
        tree.measure_files(&mut inventory.files);
        inventories.push(inventory);
    }
    names.complete = digests.len() == files.len();
    let answers = (!sources.is_empty()).then(|| resolve(sources)).flatten();
    requests
        .into_iter()
        .zip(inventories)
        .enumerate()
        .map(|(index, ((request, _), mut inventory))| {
            let mut selected_files = Vec::new();
            let mut inputs = Vec::new();
            for (&path, (owner, digest)) in &digests {
                let selected = index == *owner;
                if selected {
                    selected_files.push(path.to_owned());
                } else if inventory.imports.is_empty() {
                    continue;
                }
                inputs.push(Input {
                    path: path.to_owned(),
                    digest: digest.clone(),
                    role: Role::of_read(selected),
                });
            }
            inventory.link_calls(answers.as_ref());
            let mut reply = assemble(request, inventory, &names, selected_files, inputs)?;
            if let Some(answers) = &answers {
                reply.facts.coverage.source_call_limitations = answers.limitations.clone();
            }
            Ok(reply)
        })
        .collect()
}

fn assemble<R: SyntaxSettings>(
    request: Request<R>,
    mut inventory: symbols::Inventory,
    names: &imports::Names,
    selected_files: Vec<String>,
    inputs: Vec<Input>,
) -> Result<Reply, CollectorFailure> {
    let profile = R::profile();
    let excluded_sources = std::mem::take(&mut inventory.excluded);
    let links = std::mem::take(&mut inventory.links);
    let source = request.source;
    let scope = request.scope;
    let version = request.protocol_version;
    let direct = profile.language().imports() == ImportEvidence::DirectModules;
    let mut sections = vec![SectionName::Symbols];
    if direct {
        sections.push(SectionName::Imports);
    } else if !inventory.imports.is_empty() || !names.is_empty() {
        return Err("unexpected import evidence for this syntax profile"
            .to_owned()
            .into());
    }
    sections.push(SectionName::Unknowns);
    if inventory.calls.is_some() {
        sections.push(SectionName::Calls);
    }
    let (imports, targets) = inventory.imports.finish(
        names,
        &selected_files,
        &mut inventory.gaps,
        &mut inventory.evidence,
    );
    let tail = Tail {
        measures: None,
        files_read: selected_files.len(),
        selected_files,
        gaps: inventory.gaps,
        evidence: inventory.evidence.into_values().collect(),
    };
    let head = Head {
        provenance: Provenance::native(
            profile,
            (env!("ARCHKEEL_VERSION"), env!("ARCHKEEL_CODE_DIGEST")),
            (
                env!("ARCHKEEL_RUSTC_VERSION"),
                env!("CARGO_PKG_RUST_VERSION"),
            ),
        ),
        git_head: source.git_head,
        dirty: serde_json::to_value(source.dirty).map_err(|e| e.to_string())?,
        scope: scope.roots,
        sections: sections.iter().copied().map(SectionName::as_str).collect(),
        features: vec![],
        constructs: vec![],
        inputs,
        source_digest: None,
        files: inventory.files,
        imports: targets,
        validation: Validation {
            registered: vec![Registered::of(&sections, &[])],
            interface: InterfaceNeed::Nothing,
            standard_library: profile.as_str().to_owned(),
        },
    };
    let mut reply = archkeel_wire::typed::assemble(reply_version(version), head, |writer| {
        writer.write_typed_section::<SymbolFact>(|out| out.write_all(&inventory.symbols))?;
        if direct {
            writer.write_typed_section::<ImportFact>(|out| out.write_all(&imports))?;
        }
        writer.write_typed_section::<GapFact>(|out| out.write_all(&tail.gaps))?;
        if let Some(calls) = &inventory.calls {
            writer.write_typed_section::<CallFact>(|out| out.write_all(calls))?;
        }
        Ok(tail)
    })?;
    reply.facts.excluded_sources = excluded_sources;
    reply.facts.source_call_candidates = links;
    reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Unsupported,
        publication_surface: LimitSupport::Unsupported,
    });
    reply.facts.scope_premise = Some(if direct {
        "File modules, written imports and types written in full only. No type or visibility resolution. \
         A call link comes from a call resolver and is for navigation only."
            .into()
    } else {
        "File-based syntax inventory only. Imports, visibility and call targets are not resolved."
            .into()
    });
    Ok(reply)
}

/// The files of another JVM language under the roots, and its test set files beside them in a
/// production scan: the scan does not read them, so it states them.
fn other_language(names: &[String], scope: &Scope, excluded: &[String]) -> Vec<ExcludedSource> {
    names
        .iter()
        .filter(|name| !excluded.iter().any(|dir| Path::new(name).starts_with(dir)))
        .filter(|name| {
            scope
                .roots
                .iter()
                .any(|dir| dir == "." || Path::new(name).starts_with(dir))
                || unread_test_source(name, scope)
        })
        .map(|name| ExcludedSource {
            path: name.clone(),
            module: None,
        })
        .collect()
}

/// A test source outside every root of a production scan. It can lie in a module that has no
/// production root, so the whole candidate list is searched, not the modules of the roots.
fn unread_test_source(name: &str, scope: &Scope) -> bool {
    scope.exclude_test_sources == Some(true) && layout::is_test_source(name)
}

/// The module of a test set file outside the roots, when its path under the set gives a package
/// in the namespace: a rule on that package can then name the left-out side (#3038).
fn test_set_module(name: &str, namespace: &str) -> Option<ModuleName> {
    let inner = layout::under_test_set(name)?;
    let stem = Path::new(&inner).with_extension("");
    let module = stem.to_str()?.replace('/', ".");
    // An empty namespace holds every package (AD-4469).
    let in_namespace = namespace.is_empty()
        || module
            .strip_prefix(namespace)
            .is_some_and(|rest| rest.starts_with('.'));
    in_namespace.then(|| ModuleName::new(&module))
}

/// The selected files with their module and test flag, and the files that the scope leaves out
/// on purpose: test sources of a production scan, also below a root that lies in a test directory
/// (AD-4099), test set files beside the roots and multi-release directories.
type Selection<'a> = (Vec<(&'a str, String, bool)>, Vec<ExcludedSource>);

fn selected<'a>(
    names: &'a [String],
    scope: &Scope,
    excluded: &[String],
) -> Result<Selection<'a>, String> {
    let mut selected = Vec::new();
    let mut dropped = Vec::new();
    let mut modules = std::collections::BTreeSet::new();
    for name in names {
        let path = Path::new(name);
        if excluded.iter().any(|dir| path.starts_with(dir)) {
            continue;
        }
        let Some(relative) = scope.roots.iter().find_map(|dir| {
            if dir == "." {
                Some(path)
            } else {
                path.strip_prefix(dir).ok()
            }
        }) else {
            if layout::is_release_source(name, &scope.roots) {
                dropped.push(ExcludedSource {
                    path: name.clone(),
                    module: None,
                });
            } else if unread_test_source(name, scope) {
                dropped.push(ExcludedSource {
                    path: name.clone(),
                    module: test_set_module(name, &scope.namespace),
                });
            }
            continue;
        };
        let stem = relative.with_extension("");
        let mut module = scope.namespace.clone();
        for part in stem.iter() {
            let part = part.to_str().ok_or("invalid module path")?;
            if !module.is_empty() {
                module.push('.');
            }
            module.push_str(part);
        }
        let test = layout::is_test_source(name);
        if test && scope.exclude_test_sources == Some(true) {
            dropped.push(ExcludedSource {
                path: name.clone(),
                module: Some(ModuleName::new(&module)),
            });
            continue;
        }
        if !modules.insert(module.clone()) {
            return Err(format!("ambiguous file module {module}"));
        }
        selected.push((name.as_str(), module, test));
    }
    selected.sort();
    Ok((selected, dropped))
}

#[cfg(test)]
#[path = "../tests/unit/calls_tests.rs"]
mod calls_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_only_the_requested_language_and_scope_in_path_order() {
        let scope = Scope {
            roots: vec!["src".into()],
            namespace: "demo".into(),
            exclude_test_sources: Some(true),
        };
        let candidates = [
            "src/Z.java",
            "src/A.kt",
            "src/test/X.java",
            "src/tests/X.java",
            "other/B.java",
            "src/generated/D.java",
            "src/A.java",
        ]
        .map(String::from)
        .to_vec();
        let candidates: Vec<String> = candidates
            .into_iter()
            .filter(|name| name.ends_with(".java"))
            .collect();
        let (selected, dropped) = selected(&candidates, &scope, &["src/generated".into()]).unwrap();
        assert_eq!(
            selected,
            [
                ("src/A.java", "demo.A".into(), false),
                ("src/Z.java", "demo.Z".into(), false),
            ]
        );
        // A production scan states each test source that it leaves out.
        assert_eq!(
            dropped
                .iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            ["src/test/X.java", "src/tests/X.java"]
        );
    }

    #[test]
    fn a_production_scan_states_every_test_set_file_also_below_a_test_root() {
        // A root inside a test set gives no production file (AD-4099); `it` has a test set and
        // no production root.
        let scope = Scope {
            roots: vec!["src/main/java/demo".into(), "src/jvmTest/java/demo".into()],
            namespace: "demo".into(),
            exclude_test_sources: Some(true),
        };
        let candidates = [
            "src/main/java/demo/A.java",
            "src/jvmTest/java/demo/ATest.java",
            "src/test/java/demo/fx/BTest.java",
            "src/test/java/other/BTest.java",
            "it/src/test/java/CTest.java",
            "docs/test/D.java",
            "src/test/java11/demo/E.java",
        ]
        .map(String::from)
        .to_vec();
        let (selected, dropped) = selected(&candidates, &scope, &[]).unwrap();
        assert_eq!(
            selected,
            [("src/main/java/demo/A.java", "demo.A".into(), false)]
        );
        assert_eq!(
            dropped
                .iter()
                .map(|file| (file.path.as_str(), file.module.as_ref().map(|m| m.as_str())))
                .collect::<Vec<_>>(),
            [
                ("src/jvmTest/java/demo/ATest.java", Some("demo.ATest")),
                // A test set file outside the roots keeps the package of its set path (B3).
                ("src/test/java/demo/fx/BTest.java", Some("demo.fx.BTest")),
                ("src/test/java/other/BTest.java", None),
                ("it/src/test/java/CTest.java", None),
                // Every test source outside the roots is stated, not only the test sets (S3).
                ("docs/test/D.java", None),
                ("src/test/java11/demo/E.java", None),
            ]
        );
    }

    #[test]
    fn refuses_ambiguous_modules_across_roots() {
        let scope = Scope {
            roots: vec!["one".into(), "two".into()],
            namespace: String::new(),
            exclude_test_sources: None,
        };
        let candidates = vec!["one/A.kt".into(), "two/A.kt".into()];
        assert_eq!(
            selected(&candidates, &scope, &[]).unwrap_err(),
            "ambiguous file module A"
        );
    }
}
