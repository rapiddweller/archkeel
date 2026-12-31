// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT
//! Which module a path inside one crate names (AD-335, slice 5b-2c).
//!
//! The module index maps each module of the walk, and each inline `mod`, to the file that holds
//! it. A path starts at `crate`, `self` or `super`, or at a bare name. A bare name is local only
//! when its scope declares it once, as a child `mod` or as a `use` leaf. A function of the same
//! name does not bind a module path. Other competing declarations leave the path UNKNOWN. A name
//! that the file does not declare may come from a glob `use`; the glob is followed into the
//! module that it names, and one that the scan cannot follow is UNKNOWN. Anything that is no
//! module (a type, a function, a crate) gives no edge.
//!
//! A name after a module that is no child module of it, with more names after it, is read as a
//! member of that module by the same rules (AD-772, #1517): in `crate::c::other::b::g`, a `use`
//! of `c` that names a module or a crate root (`crate`, an alias of `extern crate self`, a crate
//! of the workspace), or a glob of `c` that brings in `other`, takes the path on to that module.
//! An item of the module (a type, a trait) ends the walk there, with its route (AD-604).

use crate::resolve::classify;
use crate::scan::{Reference, Via};
use alias::Aliases;
mod alias;
mod climb;
mod filled;
mod outcome;
mod state;
mod walk;
use outcome::Reach;
pub(crate) use outcome::{Edge, Outcome};
use state::lexical;
pub(crate) use state::MAX_HOPS;
pub(crate) use state::{index, Frame, Index};

impl<'a> Index<'a> {
    /// From the module `start` of the walk, down the modules that `rest` names.
    pub(crate) fn reach(&self, start: &str, rest: &[String]) -> Outcome {
        self.follow(start, 0, rest)
    }
    /// The reason why a path of a value or a `use` leaf that ends at the child module of `edge`
    /// may name an item of the parent module with the same name too (#1405). A module shares the
    /// type namespace with each type, so that item is a value (`mod reply; pub fn reply() {}`):
    /// the file declares the name more than once, or a glob or a macro at module level of the
    /// parent can add it. A glob path names a module or an enum only and never asks this.
    pub(crate) fn module_or_item(&self, edge: &Edge) -> Option<String> {
        if edge.symbol.is_some() {
            return None;
        }
        let (parent, name) = edge.lexical.rsplit_once('.')?;
        let frame = self
            .file_of(parent)
            .and_then(|file| self.frames.get(file))?;
        let scan = &frame.module.scan;
        let may = scan.counts.get(name).is_some_and(|count| *count > 1);
        may.then(|| {
            format!(
                "A path that ends at the module {} may name the item {name} of {parent}",
                edge.lexical
            )
        })
    }
    /// The item with the name of the module `edge`, in its parent module.
    pub(crate) fn item_of_parent(&self, edge: &Edge) -> Option<Edge> {
        let (parent, name) = edge.lexical.rsplit_once('.')?;
        Some(Edge {
            module: self.file_of(parent)?.to_owned(),
            lexical: parent.to_owned(),
            symbol: Some(name.to_owned()),
            has_tail: false,
            level: edge.level,
        })
    }
    /// What the path of `reference`, written in `frame`, names.
    pub(crate) fn resolve(&self, frame: &Frame<'_>, reference: &Reference) -> Outcome {
        self.resolve_from(frame, reference, Reach::Import(frame.module.crate_index))
    }
    /// The last module that the path itself writes, before a re-export takes it on.
    pub(crate) fn written(&self, frame: &Frame<'_>, reference: &Reference) -> Outcome {
        self.resolve_from(frame, reference, Reach::Written)
    }
    /// The same for a path from the crate root `start` of another crate.
    pub(crate) fn written_below(&self, start: &str, rest: &[String]) -> Outcome {
        self.walk(start, 0, rest, (0, Reach::Written))
    }
    fn resolve_from(&self, frame: &Frame<'_>, reference: &Reference, reach: Reach) -> Outcome {
        let lexical = lexical(frame, &reference.scope);
        self.path(
            frame,
            &reference.names,
            reference.absolute,
            (&lexical, matches!(reference.via, Via::Path)),
            (0, reach),
        )
    }
    /// The path that `reference` names through the `use` leaves of its file when it starts at
    /// another crate: `use dep::m; m::f()` names `dep::m::f` (AD-604). Each step needs the one
    /// declaration of its name, as `bare` does.
    pub(crate) fn crate_path(
        &self,
        frame: &Frame<'_>,
        reference: &Reference,
    ) -> Option<Vec<String>> {
        let scan = &frame.module.scan;
        let mut names = reference.names.clone();
        for _ in 0..=MAX_HOPS {
            let first = names.first()?;
            let alias = Aliases::in_prelude(&self.aliases, frame.root, first);
            let found = classify(first, frame.krate, &scan.shadows, false).filter(|_| !alias);
            if matches!(found, Some(crate::resolve::Found::Edge(_))) {
                return (names.len() > 1).then_some(names);
            }
            let [leaf] = frame.bound(first) else {
                return None;
            };
            if scan.counts.get(first) != Some(&1) {
                return None;
            }
            let mut full = leaf.names.clone();
            full.extend_from_slice(&names[1..]);
            names = full;
        }
        None
    }
    /// Whether `name` is an alias of the extern prelude for the target that holds `module`.
    pub(crate) fn is_alias(&self, module: &str, name: &str) -> bool {
        let root = self.frames.get(module).map(|frame| frame.root);
        root.is_some_and(|root| Aliases::in_prelude(&self.aliases, root, name))
    }
    /// From the module `start`, down each segment that names a child module.
    fn follow(&self, start: &str, level: i64, rest: &[String]) -> Outcome {
        self.walk(start, level, rest, (0, Reach::Module))
    }
}

#[cfg(test)]
#[path = "../tests/unit/modules_tests.rs"]
mod tests;
