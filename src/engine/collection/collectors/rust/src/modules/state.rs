// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module index state and its construction.

use super::alias::Aliases;
use super::climb::inside;
use super::outcome::Outcome;
use crate::definitions::{Form, Owner};
use crate::macro_marks::macros_that;
use crate::resolve::{classify, Found, Named};
use crate::scan::{Reference, Via};
use crate::tree::Module;
use crate::workspace::{Crate, Workspace};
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
    /// The modules in which the call of a workspace macro can write a `use` or a `mod`.
    pub(super) filled: BTreeSet<String>,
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
        filled: BTreeSet::new(),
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

    /// Whether a name declared twice in `scope` is an unambiguous module + function pair.
    pub(super) fn is_module_and_function(
        &self,
        scope: &[String],
        first: &str,
        (here_count, here_mod): (Option<usize>, bool),
        here_bound: &[&Reference],
    ) -> bool {
        let scan = &self.module.scan;
        here_count == Some(2)
            && (here_mod || !here_bound.is_empty())
            && here_bound
                .iter()
                .all(|leaf| matches!(leaf.via, Via::Use { block: false, .. }))
            && scan.definitions.iter().any(|definition| {
                definition.scope == scope
                    && definition.name == first
                    && definition.form == Form::Function
                    && definition.owner == Owner::Module
            })
            && scan.concerns.is_empty()
    }

    /// The path of `reference` through each `use` leaf, when two or more leaves of its lexical
    /// module are the only declarations of its first name (`cfg` alternatives, or two blocks).
    pub(crate) fn alternatives(&self, reference: &Reference) -> Vec<Reference> {
        let Some((first, rest)) = reference.names.split_first() else {
            return Vec::new();
        };
        if reference.absolute || rest.is_empty() {
            return Vec::new();
        }
        let leaves: Vec<_> = (self.bound(first).iter())
            .filter(|leaf| leaf.scope == reference.scope)
            .collect();
        let key = (reference.scope.clone(), first.clone());
        if leaves.len() < 2
            || self.module.scan.scoped_counts.get(&key) != Some(&leaves.len())
            || leaves.iter().any(|leaf| leaf.names.first() == Some(first))
        {
            return Vec::new();
        }
        let through = |leaf: &&&Reference| {
            let names: Vec<_> = leaf.names.iter().chain(rest).cloned().collect();
            Some(Reference {
                root: names.first()?.clone(),
                absolute: leaf.absolute,
                names,
                alternative: true,
                ..reference.clone()
            })
        };
        leaves.iter().filter_map(through).collect()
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
    /// Without a compiler, a name that such a macro call adds has no target.
    pub(crate) fn hold_macro_names(&mut self, modules: &[Module]) {
        const BINDS: [&str; 3] = ["use", "mod", "extern"];
        let binds = |words: &BTreeSet<String>| BINDS.iter().any(|word| words.contains(*word));
        let binding = macros_that(modules, |words, _| binds(words));
        let known = macros_that(modules, |_, _| true);
        for module in modules {
            let calls = module.scan.module_calls.iter();
            let calls = calls.filter(|call| {
                let name = call.name.as_str();
                binding.contains(name) || (known.contains(name) && binds(&call.words))
            });
            self.filled.extend(calls.map(|call| {
                let scope = call.scope.iter();
                scope.fold(module.module.clone(), |id, part| format!("{id}.{part}"))
            }));
        }
    }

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

    pub(crate) fn frame(&self, module: &str) -> Option<&Frame<'a>> {
        self.frames.get(module)
    }

    pub(crate) fn rel(&self, module: &str) -> Option<&str> {
        self.frames
            .get(module)
            .map(|frame| frame.module.rel.as_str())
    }
}

impl Index<'_> {
    /// Resolve one module-level `use` or `extern crate` leaf when it starts at a crate.
    pub(super) fn leaf_crate(
        &self,
        frame: &Frame<'_>,
        name: &str,
        leaf: &Reference,
        tail: &[String],
        origin_crate: Option<usize>,
    ) -> Option<Result<(String, Vec<String>), Outcome>> {
        let own = leaf.names.first().map(String::as_str) == Some(name);
        let none = BTreeSet::new();
        let shadows = (!own).then_some(&frame.module.scan.shadows);
        let head = (
            leaf.names.as_slice(),
            leaf.absolute,
            shadows.unwrap_or(&none),
        );
        self.crate_step(frame, head, tail, origin_crate)
    }

    /// Look up the single unambiguous module-level `use` leaf for `name` in lexical module `cur`
    /// when `cur` belongs to `origin_crate`, returning `(target_frame, leaf, reexported)`.
    pub(super) fn sole_leaf(
        &self,
        cur: &str,
        name: &str,
        origin_crate: usize,
    ) -> Option<(&Frame<'_>, &Reference, bool)> {
        let target = self.file_of(cur).and_then(|file| self.frames.get(file))?;
        if target.module.crate_index != origin_crate {
            return None;
        }
        let scan = &target.module.scan;
        let scope = target.scope_of(cur);
        if scan.scoped_counts.get(&(scope, name.to_owned())).copied() != Some(1) {
            return None;
        }
        let leaves = target.module_leaves(name, cur);
        let [leaf] = leaves.as_slice() else {
            return None;
        };
        let reexported = matches!(leaf.via, Via::Use { reexport: true, .. });
        Some((target, *leaf, reexported))
    }

    /// Classify a path whose first segment may name a crate: returns either a workspace crate root
    /// with remaining segments to walk, or an immediate `Outcome` (`Crate` / `Unknown`).
    pub(super) fn crate_step(
        &self,
        frame: &Frame<'_>,
        (head, absolute, shadows): (&[String], bool, &BTreeSet<String>),
        tail: &[String],
        origin_crate: Option<usize>,
    ) -> Option<Result<(String, Vec<String>), Outcome>> {
        let first = head.first()?;
        if self.aliases.in_prelude(frame.root, first) {
            return None;
        }
        let same_crate = origin_crate == Some(frame.module.crate_index);
        match classify(first, frame.krate, shadows, absolute)? {
            Found::Edge(Named::Package { package, written }) => {
                match self.workspace.member_of(frame.krate, &written) {
                    Ok(Some(member)) => {
                        let rest = head[1..].iter().chain(tail).cloned().collect();
                        Some(Ok((member.module.clone(), rest)))
                    }
                    Ok(None) if same_crate => {
                        Some(Err(Outcome::Crate(Named::Package { package, written })))
                    }
                    Ok(None) => None,
                    Err(reason) => Some(Err(Outcome::Unknown(reason))),
                }
            }
            Found::Edge(Named::Registry(package))
                if self.workspace.primary_of(&package).is_some() =>
            {
                let reason = format!(
                    "A registry name of a crate of the workspace may be that crate: {first}"
                );
                Some(Err(Outcome::Unknown(reason)))
            }
            Found::Edge(named @ (Named::Sysroot(_) | Named::Registry(_))) if same_crate => {
                Some(Err(Outcome::Crate(named)))
            }
            Found::Shadowed if same_crate => Some(Err(Outcome::Unknown(format!(
                "A local name equals a crate name: {first}"
            )))),
            _ => None,
        }
    }
}

/// The deepest chain of explicit imports that the resolver follows.
pub(crate) const MAX_HOPS: usize = 8;
