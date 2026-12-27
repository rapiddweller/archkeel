// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The walk of a path through the module index: from its first name (`path`, `bare`, `unbound`),
//! down its modules (`walk`), through a member that a `use` leaf or a glob of a module gives
//! (`member`, `through_glob`, AD-772), and into another crate of the workspace (`through_crate`).
//! These steps call each other, so they stay in one file. The entry points of the resolver in
//! `modules.rs` call them; they call no entry point.

use super::alias::Aliases;
use super::climb::{ascend, inside};
use super::filled;
use super::outcome::{Edge, Outcome, Reach};
use super::state::{lexical, Frame, Index, MAX_HOPS};
use crate::resolve::classify;
use crate::scan::Reference;
use std::collections::BTreeSet;

impl Index<'_> {
    /// `place` is the lexical module and whether a glob may bind the first name. A `use` path
    /// does not look into globs: a glob and the path would wait for each other.
    pub(super) fn path(
        &self,
        frame: &Frame<'_>,
        names: &[String],
        absolute: bool,
        place: (&str, bool),
        (hops, reach): (usize, Reach),
    ) -> Outcome {
        if hops > MAX_HOPS {
            return Outcome::Unknown("A chain of use items is too long to follow".to_owned());
        }
        let (lexical, globs) = place;
        let Some(first) = names.first().map(String::as_str) else {
            return Outcome::None;
        };
        // Edition 2015: a `use` path and a `::` path start at the crate root, so a first name
        // that is a module of the root names that module (and a crate name is no module).
        if matches!(
            frame.krate.manifest.edition,
            archkeel_facts::cargo::CargoEdition::Unknown(_)
        ) {
            return Outcome::Unknown("The Rust edition is unknown".to_owned());
        }
        let rooted = !frame.krate.manifest.has_extern_prelude() && (absolute || !globs);
        let root_child = format!("{}.{first}", frame.root);
        if rooted && !["crate", "self", "super"].contains(&first) {
            if self.lexical.contains_key(&root_child) {
                return self.walk(frame.root, 0, names, (hops, reach));
            }
            // The alias of the root is an item of the root, not a name of the extern prelude.
            if let Some(found) = self.prelude_edge(frame, names, (hops, reach)) {
                return found;
            }
        }
        if absolute {
            return self
                .prelude_edge(frame, names, (hops, reach))
                .unwrap_or(Outcome::None);
        }
        let (mut cur, mut level) = (lexical.to_owned(), 1);
        let at = match first {
            "crate" => {
                (cur, level) = (frame.root.to_owned(), 0);
                1
            }
            "self" | "super" => {
                let start = usize::from(first == "self");
                match ascend(frame.root, &cur, names, start) {
                    Ok((above, ups, at)) => {
                        (cur, level) = (above, level + ups);
                        at
                    }
                    Err(reason) => return Outcome::Unknown(reason.to_owned()),
                }
            }
            _ => return self.bare(frame, names, place, (hops, reach), globs),
        };
        self.walk(&cur, level, &names[at..], (hops, reach))
    }
    /// What `names` names when its first name is in the extern prelude: `extern crate self as me;`,
    /// or `extern crate base as me;` of the crate root (#1711).
    fn prelude_edge(
        &self,
        frame: &Frame<'_>,
        names: &[String],
        (hops, reach): (usize, Reach),
    ) -> Option<Outcome> {
        let first = names.first()?;
        if self.aliases.in_prelude(frame.root, first) {
            return Some(self.walk(frame.root, 0, &names[1..], (hops, reach)));
        }
        // #1711: `extern crate base as other;` in the root: `other::m` is a path into `base`.
        let krate = [self.aliases.crate_of(frame.root, first)?.to_owned()];
        let none = BTreeSet::new();
        self.through_crate(frame, (&krate, true, &none), &names[1..], (0, hops, reach))
    }
    /// `follow` after `hops` steps through `use` leaves. A segment that is no child module and
    /// has more segments after it is read as a member of its module (`member`, #1517).
    pub(super) fn walk(
        &self,
        start: &str,
        level: i64,
        rest: &[String],
        (hops, reach): (usize, Reach),
    ) -> Outcome {
        let mut cur = start.to_owned();
        let mut used = 0;
        while let Some(part) = rest.get(used) {
            let next = format!("{cur}.{part}");
            if self.lexical.contains_key(&next) {
                cur = next;
            } else if let Some(root) = (reach != Reach::Written)
                .then(|| self.aliases.member(&cur, part))
                .flatten()
            {
                cur = root.to_owned();
            } else {
                break;
            }
            used += 1;
        }
        if self.lexical.contains_key(&cur) {
            if let Some(found) = self.walk_tail(&cur, level, &rest[used..], (hops, reach)) {
                return found;
            }
        }
        let Some(module) = self.lexical.get(&cur) else {
            return Outcome::Unknown(format!("The module {cur} is not in the walk"));
        };
        Outcome::Edge(Edge {
            module: (*module).to_owned(),
            lexical: cur,
            symbol: rest.get(used).cloned(),
            level,
        })
    }
    fn bare(
        &self,
        frame: &Frame<'_>,
        names: &[String],
        place: (&str, bool),
        (hops, reach): (usize, Reach),
        globs: bool,
    ) -> Outcome {
        // The alias check reads the count and the bindings of the whole file. The one declaration of
        // the name is read in the inline module of the path: a declaration of a child module is no
        // name here, and a glob of the child stays a glob (AD-614). Within the module the rule is
        // the old one: a name that it declares more than once is UNKNOWN.
        let first = &names[0];
        let aliased = self.aliases.in_prelude(frame.root, first);
        if first == "Self" || (names.len() < 2 && !aliased) {
            return Outcome::None;
        }
        let count = frame.module.scan.counts.get(first).copied().unwrap_or(0);
        let child = format!("{}.{first}", place.0);
        let bound = frame.bindings.get(first.as_str());
        let local = self.lexical.contains_key(&child) || bound.is_some();
        // The one declaration of the alias name may be the alias item of the crate root itself.
        let aliases = &frame.module.scan.self_aliases;
        let own =
            frame.module.module == frame.root && aliases.contains(&(Vec::new(), first.clone()));
        if count == 0 && !local {
            if let Some(found) = self.unbound(frame, names, (place.0, hops, reach), globs) {
                return found;
            }
            return Outcome::None;
        }
        // A `use` or a `mod` hides the alias in its own scope only; the declaration of any other
        // kind, and one in a function body, are not placed.
        let scopes: Vec<(String, bool)> = (bound.into_iter().flatten())
            .map(|leaf| {
                (
                    lexical(frame, &leaf.scope),
                    matches!(leaf.via, crate::scan::Via::Use { block: true, .. }),
                )
            })
            .collect();
        let here = (place.0, self.lexical.contains_key(&child));
        if aliased && Aliases::contested((count, own), &scopes, here) {
            let reason =
                format!("A name that the file declares may hide the alias of the crate: {first}");
            return Outcome::Unknown(reason);
        }
        if !local {
            return Outcome::None;
        }
        let scope = frame.scope_of(place.0);
        let scan = &frame.module.scan;
        let here_count = scan
            .scoped_counts
            .get(&(scope.clone(), first.clone()))
            .copied();
        let here_bound: Vec<&Reference> = (bound.into_iter().flatten())
            .copied()
            .filter(|leaf| lexical(frame, &leaf.scope) == place.0)
            .collect();
        if here_count.unwrap_or(0) == 0 && here_bound.is_empty() && !here.1 {
            return self
                .unbound(frame, names, (place.0, hops, reach), globs)
                .unwrap_or(Outcome::None);
        }
        let module_and_function =
            frame.is_module_and_function(&scope, first, (here_count, here.1), &here_bound);
        if here_count != Some(1) && !module_and_function {
            let reason =
                format!("A name that the file declares more than once may name a module: {first}");
            return Outcome::Unknown(reason);
        }
        match (!here_bound.is_empty()).then_some(here_bound) {
            // The `use` leaf of this file has a record of its own.
            Some(_) if reach == Reach::Written => Outcome::None,
            Some(bindings) => {
                let binding = bindings[0];
                let at = lexical(frame, &binding.scope);
                let mut full = binding.names.clone();
                full.extend_from_slice(&names[1..]);
                // The only declaration of the name is this leaf, and its path starts with the
                // same name: the path cannot start at the leaf itself (`use dep::{dep}`). It
                // starts at a crate, and the name is no declaration for it.
                if binding.names.first() == Some(first) {
                    let unbound = self.unbound(frame, &full, (&at, hops, reach), false);
                    return unbound.unwrap_or(Outcome::None);
                }
                self.path(
                    frame,
                    &full,
                    binding.absolute,
                    (&at, false),
                    (hops + 1, reach),
                )
            }
            None if here.1 => self.walk(&child, 1, &names[1..], (hops, reach)),
            // The one declaration here is an item, not a module: the path names no module.
            None => Outcome::None,
        }
    }
    /// A name that the file does not declare: the own package from a binary, a crate, a name from
    /// the prelude, or a name that a glob `use` brings in.
    fn unbound(
        &self,
        frame: &Frame<'_>,
        names: &[String],
        (lexical_at, hops, reach): (&str, usize, Reach),
        globs: bool,
    ) -> Option<Outcome> {
        let first = &names[0];
        let primary = frame.krate.primary.as_ref();
        let aliased = self.aliases.in_prelude(frame.root, first);
        if *first == frame.krate.ident && !aliased {
            let lib = primary.filter(|root| root.module != frame.root)?;
            return Some(self.walk(&lib.module, 0, &names[1..], (hops, reach)));
        }
        let none = BTreeSet::new();
        // A glob of an inline module reaches only its module and below; `use me::b::*` is no alias.
        let reaching: Vec<&&Reference> = frame
            .globs
            .iter()
            .filter(|glob| inside(lexical_at, &lexical(frame, &glob.scope)))
            .filter(|glob| !(aliased && glob.names.first() == Some(first)))
            .collect();
        let alias = || self.prelude_edge(frame, names, (hops, reach));
        let crate_name = !aliased && classify(first, frame.krate, &none, false).is_some();
        if crate_name || reaching.is_empty() {
            return alias();
        }
        if !globs {
            let reason =
                format!("A use path starts with a name that a glob import may bring in: {first}");
            return Some(Outcome::Unknown(reason));
        }
        for glob in reaching {
            match self.through_glob(frame, glob, names, (hops, reach)) {
                Outcome::None => {}
                found => return Some(found),
            }
        }
        alias()
    }
    fn walk_tail(
        &self,
        cur: &str,
        level: i64,
        tail: &[String],
        (hops, reach): (usize, Reach),
    ) -> Option<Outcome> {
        match tail {
            _ if reach == Reach::Written => None,
            [name] => self.leaf_target(cur, name, &[], level, (hops, reach.origin_crate()?)),
            [_, _, ..] => self.member(cur, level, tail, (hops, reach)),
            [] => None,
        }
    }

    /// What `names` names when its first name is a member of the lexical module `at` and more
    /// names follow it (AD-772). `None` when it is an item of `at`: the path names `at`. Each step
    /// uses up a name, and each `use` leaf that `bare` follows counts a hop.
    fn member(
        &self,
        at: &str,
        level: i64,
        names: &[String],
        (hops, reach): (usize, Reach),
    ) -> Option<Outcome> {
        let frame = self.file_of(at).and_then(|file| self.frames.get(file))?;
        // An empty last name lets the member end at a module, as `through_glob` does.
        let probe = [names[0].clone(), String::new()];
        match self.bare(frame, &probe, (at, true), (hops + 1, reach), true) {
            Outcome::Edge(edge) if edge.symbol.as_deref().is_none_or(str::is_empty) => {
                Some(self.walk(&edge.lexical, level, &names[1..], (hops + 1, reach)))
            }
            Outcome::Edge(_) => None,
            Outcome::Crate(named) => Some(Outcome::Crate(named)),
            Outcome::Unknown(reason) => Some(Outcome::Unknown(reason)),
            Outcome::None if self.adds(at, &names[0]) => Some(macro_name(&names[0], at)),
            Outcome::None => {
                match filled::undeclared_or_crate(self, frame, at, names, reach.origin_crate())? {
                    Ok((root, rest)) => Some(self.walk(&root, level, &rest, (hops + 1, reach))),
                    Err(outcome) => Some(outcome),
                }
            }
        }
    }

    /// Resolve a single-segment member `name` of `cur` when `cur` binds it via one unambiguous
    /// module-level `use` (or `extern crate`) to an external/sysroot crate or a non-reexported
    /// workspace crate, keeping local re-export facades at `cur` (AD-604).
    fn leaf_target(
        &self,
        cur: &str,
        name: &str,
        tail: &[String],
        level: i64,
        (hops, origin_crate): (usize, usize),
    ) -> Option<Outcome> {
        let (target, leaf, reexported) = self.sole_leaf(cur, name, origin_crate)?;
        if let Some(step) = self.leaf_crate(target, name, leaf, tail, Some(origin_crate)) {
            return match step {
                Ok((root, rest)) if !reexported => {
                    Some(self.walk(&root, level, &rest, (hops + 1, Reach::Import(origin_crate))))
                }
                Ok(_) => None,
                Err(outcome) => Some(outcome),
            };
        }
        let mut full = leaf.names.clone();
        full.extend_from_slice(tail);
        let place = (cur, false);
        match self.path(
            target,
            &full,
            leaf.absolute,
            place,
            (hops + 1, Reach::Import(origin_crate)),
        ) {
            Outcome::Edge(edge)
                if !reexported
                    && self
                        .frames
                        .get(edge.module.as_str())
                        .is_some_and(|f| f.module.crate_index != origin_crate) =>
            {
                Some(Outcome::Edge(edge))
            }
            found @ (Outcome::Crate(_) | Outcome::Unknown(_)) => Some(found),
            _ => None,
        }
    }

    /// The path `head` + `tail` when `head` starts at a crate: into the workspace crate when it
    /// is one, or `Outcome::Crate` for sysroot/external crates within the origin crate.
    fn through_crate(
        &self,
        frame: &Frame<'_>,
        head: (&[String], bool, &BTreeSet<String>),
        tail: &[String],
        (level, hops, reach): (i64, usize, Reach),
    ) -> Option<Outcome> {
        match self.crate_step(frame, head, tail, reach.origin_crate())? {
            Ok((root, rest)) => Some(self.walk(&root, level, &rest, (hops + 1, reach))),
            Err(outcome) => Some(outcome),
        }
    }
    /// What `names` names when the glob `use` brings in its first name, or `None`. The glob is
    /// read only when the resolver of `use` paths takes its whole path to a module of the crate,
    /// which no macro call at module level may fill, or names an external crate. Any other glob
    /// may bring in the name, so the path is UNKNOWN.
    fn through_glob(
        &self,
        frame: &Frame<'_>,
        glob: &Reference,
        names: &[String],
        (hops, reach): (usize, Reach),
    ) -> Outcome {
        let at = lexical(frame, &glob.scope);
        // An empty last name lets the path end at a module (`use yy::*;`, `use crate::*;`).
        let mut target = glob.names.clone();
        target.push(String::new());
        // The glob has a record of its own, so follow it also for the module that the path writes.
        let follow = match reach {
            Reach::Written => Reach::Module,
            Reach::Module | Reach::Import(_) => reach,
        };
        let mut reached = self.path(
            frame,
            &target,
            glob.absolute,
            (&at, false),
            (hops + 1, follow),
        );
        // A glob of a crate of the workspace (`use base::*;`) brings in the names of its root.
        if reached == Outcome::None && self.external(frame, glob) {
            let (tail, none) = ([String::new()], BTreeSet::new());
            match self.through_crate(
                frame,
                (&glob.names, glob.absolute, &none),
                &tail,
                (0, hops, Reach::Module),
            ) {
                Some(found) => reached = found,
                None => return Outcome::None,
            }
        }
        match reached {
            Outcome::Unknown(reason) => glob_unknown(&names[0], &reason),
            Outcome::Edge(edge) if edge.symbol.as_deref().is_none_or(str::is_empty) => {
                if reach == Reach::Written {
                    let child = format!("{}.{}", edge.lexical, names[0]);
                    return match self.lexical.contains_key(&child) {
                        true => self.walk(&child, 1, &names[1..], (hops, reach)),
                        false => Outcome::None,
                    };
                }
                let Some(target) = self.frames.get(edge.module.as_str()) else {
                    return glob_unknown(&names[0], "the module of the glob is not in the walk");
                };
                let at = (edge.lexical.as_str(), true);
                let bare = |names: &[String]| self.bare(target, names, at, (hops + 1, reach), true);
                let is_module = |found: &Outcome| matches!(found, Outcome::Edge(end) if end.symbol.as_deref().is_none_or(str::is_empty));
                match bare(names) {
                    Outcome::None => self.glob_none(&edge, names, (hops, reach)),
                    // An item that the module re-exports: the path names that module (AD-772).
                    found @ Outcome::Edge(_)
                        if !is_module(&found)
                            && !is_module(&bare(&[names[0].clone(), String::new()])) =>
                    {
                        Outcome::Edge(Edge {
                            symbol: Some(names[0].clone()),
                            ..edge
                        })
                    }
                    found => found,
                }
            }
            _ => Outcome::None,
        }
    }

    fn glob_none(&self, edge: &Edge, names: &[String], (hops, reach): (usize, Reach)) -> Outcome {
        if let Some(origin) = reach.origin_crate() {
            let found =
                self.leaf_target(&edge.lexical, &names[0], &names[1..], 1, (hops + 1, origin));
            if let Some(found @ (Outcome::Crate(_) | Outcome::Unknown(_))) = found {
                return found;
            }
        }
        if self.adds(&edge.lexical, &names[0]) {
            return macro_name(&names[0], &edge.lexical);
        }
        Outcome::None
    }

    /// Whether a macro call in the module `at` can add `name`, which no file declares there.
    fn adds(&self, at: &str, name: &str) -> bool {
        self.filled.contains(at)
            && (self.file_of(at).and_then(|file| self.frames.get(file))).is_some_and(|frame| {
                let key = (frame.scope_of(at), name.to_owned());
                !frame.module.scan.scoped_counts.contains_key(&key)
            })
    }
}

fn macro_name(name: &str, at: &str) -> Outcome {
    Outcome::Unknown(format!("A macro call in {at} can add the name {name}"))
}

fn glob_unknown(name: &str, why: &str) -> Outcome {
    Outcome::Unknown(format!("A glob import may bring in {name}: {why}"))
}
