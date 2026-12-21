// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish file-backed declarations for explicit syntax profiles. A file module
//! describes the path under its root. It does not assert a JVM package or export.
mod declaration;
mod imports;
mod symbols;

pub use declaration::Declaration;

use archkeel_facts::envelope::validation::{InterfaceNeed, Registered};
use archkeel_facts::envelope::{
    CollectorFailure, Input, LimitSupport, Profile, ProfileLimits, Provenance, Reply, Role,
    SectionName, Validation,
};
use archkeel_facts::language::ImportEvidence;
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{JavaRequest, KotlinRequest, Request, Scope};
use archkeel_facts::{GapFact, ImportFact, SymbolFact};
use archkeel_source::SourceTree;
use archkeel_wire::stream::{Head, SectionSink, Tail};
use std::path::Path;

/// Collect declarations from Java files within the requested source roots.
pub fn java(
    request: JavaRequest,
    candidates: Vec<String>,
    excluded: &[String],
    parse: impl Fn(&str) -> Result<Vec<Declaration>, String>,
) -> Result<Reply, CollectorFailure> {
    collect(request, candidates, excluded, Profile::Java, "java", parse)
}

/// Collect declarations from Kotlin files within the requested source roots.
pub fn kotlin(
    request: KotlinRequest,
    candidates: Vec<String>,
    excluded: &[String],
    parse: impl Fn(&str) -> Result<Vec<Declaration>, String>,
) -> Result<Reply, CollectorFailure> {
    collect(request, candidates, excluded, Profile::Kotlin, "kt", parse)
}

fn collect<R>(
    request: Request<R>,
    candidates: Vec<String>,
    excluded: &[String],
    profile: Profile,
    extension: &str,
    parse: impl Fn(&str) -> Result<Vec<Declaration>, String>,
) -> Result<Reply, CollectorFailure> {
    let source = request.source;
    let scope = request.scope;
    let version = request.protocol_version;
    let mut tree = SourceTree::open_root(&source.root)?;
    let mut inventory = symbols::Inventory::default();
    let mut inputs = Vec::new();
    for (path, module) in selected(candidates, &scope, extension, excluded)? {
        let bytes = tree
            .read(&path)
            .ok_or_else(|| format!("cannot read {path}"))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| CollectorFailure::Project(format!("invalid UTF-8 in {path}")))?;
        inventory.add(&path, &module, text, parse(text)?)?;
        inputs.push(Input {
            digest: tree
                .input_digest(&path)
                .ok_or_else(|| format!("missing digest for {path}"))?
                .to_owned(),
            path,
            role: Role::Selected,
        });
    }
    if inputs.is_empty() {
        return Err(CollectorFailure::Project(format!(
            "no .{extension} files in the requested roots"
        )));
    }
    tree.measure_files(&mut inventory.files);
    let direct = profile.language().imports() == ImportEvidence::DirectModules;
    let mut sections = vec![SectionName::Symbols];
    if direct {
        sections.push(SectionName::Imports);
    } else if !inventory.imports.is_empty() {
        return Err("unexpected import evidence for this syntax profile"
            .to_owned()
            .into());
    }
    sections.push(SectionName::Unknowns);
    let (imports, targets) = inventory.imports.finish(&mut inventory.gaps);
    let tail = Tail {
        measures: None,
        selected_files: inputs.iter().map(|i| i.path.clone()).collect(),
        files_read: inputs.len(),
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
        Ok(tail)
    })?;
    reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Unsupported,
        publication_surface: LimitSupport::Unsupported,
    });
    reply.facts.scope_premise = Some(if direct {
        "File modules and direct written imports only. No type, visibility or call resolution."
            .into()
    } else {
        "File-based syntax inventory only. Imports, visibility and call targets are not resolved."
            .into()
    });
    Ok(reply)
}

fn selected(
    names: Vec<String>,
    scope: &Scope,
    extension: &str,
    excluded: &[String],
) -> Result<Vec<(String, String)>, String> {
    let suffix = format!(".{extension}");
    let mut selected = Vec::new();
    let mut modules = std::collections::BTreeSet::new();
    for name in names {
        let path = Path::new(&name);
        if !name.ends_with(&suffix) || excluded.iter().any(|dir| path.starts_with(dir)) {
            continue;
        }
        let Some(relative) = scope.roots.iter().find_map(|dir| {
            if dir == "." {
                Some(path)
            } else {
                path.strip_prefix(dir).ok()
            }
        }) else {
            continue;
        };
        if scope.exclude_test_sources == Some(true)
            && path.iter().any(|s| s == "test" || s == "tests")
        {
            continue;
        }
        let stem = relative.with_extension("");
        let mut module = scope.namespace.clone();
        for part in stem.iter() {
            let part = part.to_str().ok_or("invalid module path")?;
            if !module.is_empty() {
                module.push('.');
            }
            module.push_str(part);
        }
        if !modules.insert(module.clone()) {
            return Err(format!("ambiguous file module {module}"));
        }
        selected.push((name, module));
    }
    selected.sort();
    Ok(selected)
}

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
        let selected = selected(candidates, &scope, "java", &["src/generated".into()]).unwrap();
        assert_eq!(
            selected,
            [
                ("src/A.java".into(), "demo.A".into()),
                ("src/Z.java".into(), "demo.Z".into()),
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
            selected(candidates, &scope, "kt", &[]).unwrap_err(),
            "ambiguous file module A"
        );
    }
}
