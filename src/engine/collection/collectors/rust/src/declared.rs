// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The manifest files and their declared dependencies for the Rust source survey.

use std::collections::BTreeSet;

use archkeel_facts::envelope::Evidence;
use archkeel_source::paths::join;
use archkeel_source::SourceTree;

use crate::builder::{Builder, Form, Origin};
use crate::resolve::Named;
use crate::scan::{Reference, Site};
use crate::workspace::{Crate, Workspace};

impl Builder {
    /// State what Cargo declares in each manifest. The model uses the compiler inventory for door rules.
    pub(crate) fn declare_dependencies(
        &mut self,
        workspace: &Workspace,
        namespace: &str,
        taken: &BTreeSet<&str>,
        source: &mut SourceTree,
    ) {
        for krate in &workspace.crates {
            let rel = join(&krate.dir, "Cargo.toml");
            let text = krate.text.as_str();
            source.select(&rel);
            let mut module = format!("{namespace}.{}.cargo_toml", krate.ident);
            while taken.contains(module.as_str()) {
                module.push('_');
            }
            let first = text.lines().next().unwrap_or("").trim_end();
            let cited = Evidence::at(&rel, 1, 1, 0, first);
            self.file(
                (&rel, &module, archkeel_facts::identity::package_of(&module)),
                text.trim().is_empty(),
                None,
                cited,
                archkeel_facts::envelope::Publication::ImportsOnly,
            );
            self.manifests.push(rel.clone());
            self.declared_edges(workspace, krate, &module);
        }
    }

    /// The edge of each dependency that the manifest of `krate` declares.
    fn declared_edges(&mut self, workspace: &Workspace, krate: &Crate, module: &str) {
        let rel = join(&krate.dir, "Cargo.toml");
        let exclude = self.exclude_tests;
        let others = krate
            .manifest
            .scoped_dependencies(exclude)
            .filter(|dependency| dependency.package != krate.ident);
        for dependency in others {
            let (line, excerpt) = krate.lines.find(dependency.kind, &dependency.key);
            let reference = Reference {
                root: dependency.package.clone(),
                path: format!(
                    "{}: {}",
                    crate::manifest_lines::section(dependency.kind),
                    dependency.key
                ),
                site: Site {
                    line,
                    end_line: line,
                    column: 0,
                    excerpt,
                },
                absolute: true,
                ..Reference::default()
            };
            let from = Origin {
                module,
                rel: &rel,
                form: Form::Declared,
            };
            let package = dependency.package.clone();
            let written = crate::workspace::ident(&dependency.key);
            let named = if krate.manifest.remote.contains(&written) {
                Named::Registry(package)
            } else {
                Named::Package { package, written }
            };
            self.import((workspace, krate), None, from, &reference, &named);
        }
    }
}
