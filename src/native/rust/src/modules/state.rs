// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module index state and its construction.

use super::alias::Aliases;
use super::climb::inside;
use crate::crates::{Crate, Workspace};
use crate::resolve::classify;
use crate::scan::{Reference, Via};
use crate::tree::Module;
use std::collections::{BTreeMap, BTreeSet};

/// One file of the walk, with the names that it binds.
pub(crate) struct Frame<'a> {
    pub module: &'a Module,
    pub(super) krate: &'a Crate,
    /// The module id of the root of the target that holds the file.
    pub(super) root: &'a str,
    pub(super) bindings: BTreeMap<&'a str, Vec<&'a Reference>>,
    pub(super) globs: Vec<&'a Reference>,
}

pub(crate) struct Index<'a> {
    pub(super) workspace: &'a Workspace,
    /// A module or inline module, by its dotted id, to the module id of its file.
    pub(super) lexical: BTreeMap<String, &'a str>,
    pub(super) frames: BTreeMap<&'a str, Frame<'a>>,
    binary_roots: BTreeMap<&'a str, Option<&'a str>>,
    /// The names that `extern crate self as name;` binds to a crate root.
    pub(super) aliases: Aliases,
}

pub(crate) fn index<'a>(workspace: &'a Workspace, modules: &'a [Module]) -> Index<'a> {
    let mut binary_roots = BTreeMap::new();
    for root in workspace.crates.iter().flat_map(|krate| &krate.roots) {
        binary_roots
            .entry(root.rel.as_str())
            .and_modify(|name| *name = None)
            .or_insert(root.binary.then_some(root.module.as_str()));
    }
    let mut built = Index {
        workspace,
        lexical: BTreeMap::new(),
        frames: BTreeMap::new(),
        binary_roots,
        aliases: Aliases::default(),
    };
    for module in modules {
        let Some(krate) = workspace.crates.get(module.crate_index) else {
            continue;
        };
        let Some(root) = krate
            .roots
            .iter()
            .map(|root| root.module.as_str())
            .filter(|root| inside(&module.module, root))
            .max_by_key(|root| root.len())
        else {
            continue;
        };
        built.lexical.insert(module.module.clone(), &module.module);
        built.aliases.record(module, root);
        for inline in &module.scan.inlines {
            built.lexical.insert(
                format!("{}.{}", module.module, inline.join(".")),
                &module.module,
            );
        }
        let mut frame = Frame {
            module,
            krate,
            root,
            bindings: BTreeMap::new(),
            globs: Vec::new(),
        };
        for reference in &module.scan.references {
            match &reference.via {
                crate::scan::Via::Use {
                    binding: Some(name),
                    ..
                } => frame.bindings.entry(name).or_default().push(reference),
                crate::scan::Via::Glob { .. } => frame.globs.push(reference),
                _ => {}
            }
        }
        built.frames.insert(&module.module, frame);
    }
    built
}

impl Index<'_> {
    /// The compiler-bound modules belong to different Cargo targets.
    pub(crate) fn different_targets(&self, source: &str, target: &str) -> bool {
        let target_of = |module| self.frames.get(module).map(|frame| &frame.module.target);
        target_of(source)
            .zip(target_of(target))
            .is_some_and(|(source, target)| source != target)
    }

    /// Join the compiler module to its scan file, including inline modules.
    pub(crate) fn compiler_owner(&self, name: &str, file: &str) -> Option<String> {
        if let Some((root, path)) = name.split_once('\0') {
            return self.binary_owner(root, path, file);
        }
        let (krate, suffix) = name.split_once("::").unwrap_or((name, ""));
        let mut matched = self.frames.values().filter(|frame| {
            if frame.module.rel != file || frame.krate.ident != krate {
                return false;
            }
            let lexical = if suffix.is_empty() {
                frame.root.to_owned()
            } else {
                format!("{}.{}", frame.root, suffix.replace("::", "."))
            };
            self.lexical.get(&lexical) == Some(&frame.module.module.as_str())
        });
        let (frame, None) = (matched.next()?, matched.next()) else {
            return None;
        };
        Some(frame.module.module.clone())
    }

    fn binary_owner(&self, root: &str, path: &str, file: &str) -> Option<String> {
        let target = self.binary_roots.get(root).copied().flatten()?;
        let lexical = match path.split_once("::") {
            Some((_, suffix)) => format!("{target}.{}", suffix.replace("::", ".")),
            None => target.to_owned(),
        };
        self.lexical
            .get(&lexical)
            .and_then(|owner| self.frames.get(owner))
            .filter(|frame| frame.module.target == target && frame.module.rel == file)
            .map(|frame| frame.module.module.clone())
    }
}

pub(super) fn lexical(frame: &Frame<'_>, scope: &[String]) -> String {
    scope.iter().fold(frame.module.module.clone(), |id, part| {
        format!("{id}.{part}")
    })
}

impl<'a> Frame<'a> {
    /// The crate that holds the file.
    pub(crate) fn krate(&self) -> &'a Crate {
        self.krate
    }
}

impl Frame<'_> {
    /// The lexical module of a place in the file: the file module and the enclosing inline ones.
    pub(crate) fn lexical_at(&self, scope: &[String]) -> String {
        lexical(self, scope)
    }

    /// The glob `use` items of the file.
    pub(crate) fn globs(&self) -> impl Iterator<Item = &Reference> {
        self.globs.iter().copied()
    }

    /// The `use` leaves of the file that bind `name`.
    pub(crate) fn bound(&self, name: &str) -> &[&Reference] {
        self.bindings.get(name).map_or(&[], Vec::as_slice)
    }

    /// The inline modules of the lexical module `at` below the file module, as the scan keys them.
    pub(super) fn scope_of(&self, at: &str) -> Vec<String> {
        (at.strip_prefix(self.module.module.as_str())
            .unwrap_or("")
            .split('.'))
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
    }

    /// The `use` leaves at module level of the lexical module `at` that bind `name`.
    pub(super) fn module_leaves(&self, name: &str, at: &str) -> Vec<&Reference> {
        (self.bound(name).iter().copied())
            .filter(|leaf| matches!(leaf.via, Via::Use { block: false, .. }))
            .filter(|leaf| self.lexical_at(&leaf.scope) == at)
            .collect()
    }
}

impl<'a> Index<'a> {
    /// The workspace of the walk.
    pub(crate) fn workspace(&self) -> &'a Workspace {
        self.workspace
    }

    pub(crate) fn file_of(&self, lexical: &str) -> Option<&str> {
        self.lexical.get(lexical).copied()
    }

    /// Whether the path of `glob` starts at a crate that the manifest or the sysroot names, and
    /// the file declares no name that hides it.
    pub(super) fn external(&self, frame: &Frame<'_>, glob: &Reference) -> bool {
        let Some(first) = glob.names.first() else {
            return false;
        };
        let none = BTreeSet::new();
        let declared = frame.module.scan.counts.contains_key(first);
        !declared
            && !self.aliases.in_prelude(frame.root, first)
            && classify(first, frame.krate, &none, glob.absolute).is_some()
    }

    /// Each file of the walk.
    pub(crate) fn frames(&self) -> impl Iterator<Item = &Frame<'a>> {
        self.frames.values()
    }

    pub(crate) fn frame(&self, module: &str) -> Option<&Frame<'a>> {
        self.frames.get(module)
    }

    pub(crate) fn rel(&self, module: &str) -> Option<&str> {
        self.frames
            .get(module)
            .map(|frame| frame.module.rel.as_str())
    }
}

impl Index<'_> {}

/// The deepest chain of explicit imports that the resolver follows.
pub(crate) const MAX_HOPS: usize = 8;

impl Index<'_> {}
