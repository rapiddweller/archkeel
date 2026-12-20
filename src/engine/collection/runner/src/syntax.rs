// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish file-backed declarations for explicit syntax profiles. A file module
//! describes the path under its root. It does not assert a JVM package or export.
mod sites;
mod symbols;

use crate::producer::{Observations, Production};
use archkeel_facts::envelope::validation::{InterfaceNeed, Registered};
use archkeel_facts::envelope::{
    CollectionState, CollectorFailure, Input, LimitSupport, Profile, ProfileLimits, Provenance,
    Role, SectionName, Validation,
};
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{Request, Scope};
use archkeel_facts::{GapFact, SymbolFact};
use archkeel_source::SourceTree;
use archkeel_wire::stream::{Head, SectionSink, Tail};
use std::path::Path;

pub(super) struct Syntax {
    profile: Profile,
    extension: &'static str,
    declarations: fn(&str) -> Result<Vec<sites::Declaration>, String>,
}

pub(super) const JAVA: Syntax = Syntax {
    profile: Profile::Java,
    extension: "java",
    declarations: sites::java_declarations,
};

pub(super) const KOTLIN: Syntax = Syntax {
    profile: Profile::Kotlin,
    extension: "kt",
    declarations: sites::kotlin_declarations,
};

impl Syntax {
    pub(super) fn collect<R>(
        &self,
        request: Request<R>,
        explorer: bool,
        excluded: &[String],
    ) -> Production {
        let source = request.source;
        let scope = request.scope;
        let version = request.protocol_version;
        let profile = self.profile;
        let extension = self.extension;
        let mut tree = SourceTree::open_root(&source.root)?;
        let mut inventory = symbols::Inventory::default();
        let mut inputs = Vec::new();
        for (path, module) in selected(&source.root, &scope, extension, excluded)? {
            let bytes = tree
                .read(&path)
                .ok_or_else(|| format!("cannot read {path}"))?;
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| CollectorFailure::Project(format!("invalid UTF-8 in {path}")))?;
            inventory.add(&path, &module, text, (self.declarations)(text)?)?;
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
        let sections = [SectionName::Symbols, SectionName::Unknowns];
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
            imports: vec![],
            validation: Validation {
                registered: vec![Registered::of(&sections, &[])],
                interface: InterfaceNeed::Nothing,
                standard_library: profile.as_str().to_owned(),
            },
        };
        let mut reply = archkeel_wire::typed::assemble(reply_version(version), head, |writer| {
            writer.write_typed_section::<SymbolFact>(|out| out.write_all(&inventory.symbols))?;
            writer.write_typed_section::<GapFact>(|out| out.write_all(&tail.gaps))?;
            Ok(tail)
        })?;
        reply.facts.profile_limits = Some(ProfileLimits {
            dependency_symbols: LimitSupport::Unsupported,
            interface_boundary: LimitSupport::Unsupported,
            publication_surface: LimitSupport::Unsupported,
        });
        reply.facts.scope_premise = Some(
        "File-based syntax inventory only. Imports, visibility and call targets are not resolved."
            .into(),
    );
        Ok(Observations {
            reply,
            windows: Some(CollectionState::Unsupported),
            source_calls: if explorer {
                CollectionState::Unsupported
            } else {
                CollectionState::NotRequested
            },
        })
    }
}

fn selected(
    root: &str,
    scope: &Scope,
    extension: &str,
    excluded: &[String],
) -> Result<Vec<(String, String)>, String> {
    let names = crate::git::project_files(Path::new(root), &[format!("**/*.{extension}")])
        .map_err(|e| e.to_string())?;
    let mut selected = Vec::new();
    let mut modules = std::collections::BTreeSet::new();
    for name in names {
        let path = Path::new(&name);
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
