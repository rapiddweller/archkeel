// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The state of the scan of one file: the facts that it finds and the walker that holds them. The
//! walk is in `scan.rs`; the files below it fill the facts and use only this state.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::Span;

use super::extracted::Tally;
use super::gates::Gates;
use crate::definitions::{Calls, Definition, Holder};
use crate::plant;
use crate::site::Site;
use crate::tokens::Chain;

/// A qualified path, or a `use` leaf: its first segment and the path as written.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reference {
    pub root: String,
    pub path: String,
    pub site: Site,
    /// The path starts with `::`: its first segment is a crate, and no local name hides it.
    pub absolute: bool,
    /// The segments of the path. A `use a::b::{self}` leaf is `a::b`.
    pub names: Vec<String>,
    /// The inline modules of the file that enclose the path: its lexical module.
    pub scope: Vec<String>,
    /// The end of each block that encloses the path, the inner block last.
    pub blocks: Vec<(i64, i64)>,
    pub via: Via,
    /// The path goes through one of two or more imports of its first name.
    pub alternative: bool,
    /// These imports give more than one target, and no compiler says which one the path names.
    pub unclear: bool,
}

/// How a reference comes into the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Via {
    /// A path in code, in an attribute or in the body of a macro call.
    #[default]
    Path,
    /// A leaf of a `use` item: the local name that it binds.
    Use {
        binding: Option<String>,
        reexport: bool,
        block: bool,
    },
    /// `use path::*`.
    Glob { reexport: bool, block: bool },
}

impl Via {
    /// True for a module-level `use` or glob import (outside function or block bodies).
    pub(crate) fn is_module_level(&self) -> bool {
        matches!(
            self,
            Via::Use { block: false, .. } | Via::Glob { block: false, .. }
        )
    }
}

/// A place that the scan cannot read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Concern {
    pub reason: String,
    pub site: Site,
}

/// A `mod name;` declaration: its file is not in this file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Child {
    pub name: String,
    pub path: Option<String>,
    /// The names of the inline modules that enclose the declaration.
    pub inline: Vec<String>,
    /// A `cfg(test)` on the declaration, or on an item that holds it, marks a test module.
    pub test: bool,
    /// The declaration, or an inline module that holds it, may be removed by a `cfg` (AD-383).
    pub gated: bool,
    pub gates: Option<Vec<String>>,
    /// Only the test build has the declaration.
    pub test_build: bool,
    /// The module keyword identifies a gated item in compiler coverage.
    pub gate_site: Site,
    pub site: Site,
}

#[derive(Debug, Default)]
pub(crate) struct Scan {
    pub(crate) test_only: bool,
    /// An inner attribute leaves the file to the test build.
    pub(crate) test_build: bool,
    pub(crate) calls: Calls,
    pub references: Vec<Reference>,
    pub concerns: Vec<Concern>,
    pub children: Vec<Child>,
    pub includes: Vec<(Option<String>, Site)>,
    /// Each name that the file declares or imports (any namespace, any depth): a root in it is UNKNOWN.
    pub names: BTreeSet<String>,
    pub generics: BTreeSet<String>,
    pub glob: bool,
    /// The names of `names` that can hide a crate. A name is left out only when its single source
    /// is a `use` leaf of the crate of that name (`use anyhow::anyhow;`): `anyhow::x` is in it.
    pub shadows: BTreeSet<String>,
    /// How many times the file declares or imports each name, in any namespace and at any depth.
    pub counts: BTreeMap<String, usize>,
    /// The same count for each inline module of the file (its names from the file down), with the
    /// function bodies in it: a declaration in a child module is no name of its parent (AD-614).
    pub scoped_counts: BTreeMap<(Vec<String>, String), usize>,
    pub module_counts: BTreeMap<(Vec<String>, String), usize>,
    /// The inline modules of the file, each as the names from the file down.
    pub inlines: Vec<Vec<String>>,
    pub macro_defs: Vec<MacroDef>,
    pub macro_calls: usize,
    /// The line and column of each macro call with a path that the scan does not read.
    pub unread_calls: BTreeSet<(i64, i64)>,
    pub module_calls: Vec<MacroCall>,
    /// The items, the members of the inherent `impl` blocks and the members of the traits.
    pub definitions: Vec<Definition>,
    /// The crate of each `extern crate name;` other than `self`, and its place.
    pub extern_crates: Vec<(String, Site)>,
    /// Each `extern crate self as name;` outside a function body: its inline modules and `name`.
    pub self_aliases: Vec<(Vec<String>, String)>,
    /// Each `extern crate foo as bar;` (or `extern crate foo;`) at the top level of the file, outside
    /// a function body: `bar` and `foo` (#1711).
    pub extern_aliases: Vec<(String, String)>,
    /// The structs, enums and traits at module level that every configuration has, by their
    /// inline scope: only they anchor an impl of a macro expansion (#1374).
    pub exact_items: BTreeSet<(Vec<String>, String)>,
    /// An inner attribute of the file may remove the module in some configuration.
    pub gated_file: bool,
    /// Names bound by a use that is not public outside the crate.
    pub restricted_bindings: BTreeSet<String>,
    /// The second count of the tree, for the invariant of the extraction.
    pub tally: Tally,
}

impl Scan {
    /// The file and the place of each `include!` in the file `rel` of this scan. `None`: the path is no literal, or
    /// it leaves the source tree.
    pub(crate) fn included<'a>(
        &'a self,
        rel: &'a str,
    ) -> impl Iterator<Item = (Option<String>, &'a Site)> + 'a {
        use archkeel_source::paths::{dirname, join};
        let file = move |path: &String| crate::paths::normalize(&join(dirname(rel), path));
        (self.includes.iter()).map(move |(path, site)| (path.as_ref().and_then(file), site))
    }

    /// The calls read from the file.
    pub(crate) fn call_sites(&self) -> &[crate::definitions::Call] {
        &self.calls.sites
    }

    /// Whether the scan read this free function in the given scope.
    pub(crate) fn has_function(&self, scope: &[String], name: &str) -> bool {
        self.calls
            .functions
            .contains(&(scope.to_vec(), name.to_owned()))
    }

    /// Whether the scan read this exact type item in the given scope.
    pub(crate) fn has_exact_item(&self, scope: &[String], name: &str) -> bool {
        self.exact_items
            .contains(&(scope.to_vec(), name.to_owned()))
    }
}

/// A `macro_rules!` definition and each identifier that its body writes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MacroDef {
    pub name: String,
    pub site: Site,
    /// The body writes a path with a parameter in it, as `$name::Error` or `crate::$name`.
    pub unread_path: bool,
    /// The body writes a group of imports: the compiler gives them only for the callers.
    pub unread_group: bool,
    pub words: BTreeSet<String>,
}

/// A macro call at module level, by the last name of its path.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MacroCall {
    pub name: String,
    pub site: Site,
    pub scope: Vec<String>,
    /// The call tokens hold `pub`.
    pub writes_pub: bool,
}

pub(super) struct Walker<'a> {
    pub(super) lines: Vec<&'a str>,
    pub(super) scope: crate::attrs::Scope<'a>,
    pub(super) inline: Vec<String>,
    /// The `use` item that the walk is in starts with `::`.
    pub(super) absolute_use: bool,
    /// The `use` item that the walk is in is `pub`: it re-exports.
    pub(super) public_use: bool,
    /// The end of each block that encloses the walk, the inner block last.
    pub(super) block_ends: Vec<(i64, i64)>,
    /// What the walk is inside: it decides which members are definitions.
    pub(super) holder: Holder,
    /// What a plain `self` is at the walk (AD-383).
    pub(super) gates: Gates,
    pub(super) out: Scan,
}

impl Walker<'_> {
    pub(super) fn site(&self, span: Span) -> Site {
        Site::preview(&self.lines, span)
    }

    /// The depth of the blocks (function bodies) that enclose the walk.
    pub(super) fn blocks(&self) -> usize {
        self.block_ends.len()
    }

    /// A reference by a plain path.
    pub(super) fn refer(&mut self, names: &[String], span: Span) {
        self.refer_as(names, span, (false, &Via::Path));
    }

    /// A reference that says how it was written: `absolute` (`::a::b`) and its `via`.
    pub(super) fn refer_as(&mut self, names: &[String], span: Span, (absolute, via): (bool, &Via)) {
        if let Some(first) = names.first() {
            if plant::lose("reference") {
                return;
            }
            let site = self.site(span);
            self.out.references.push(Reference {
                root: first.clone(),
                path: names.join("::"),
                site,
                absolute,
                names: names.to_vec(),
                scope: self.inline.clone(),
                blocks: self.block_ends.clone(),
                via: via.clone(),
                alternative: false,
                unclear: false,
            });
        }
    }

    /// The references of the paths that a scan of macro or attribute tokens found.
    pub(super) fn refer_written(&mut self, found: Vec<Chain>) {
        let before = self.out.references.len();
        for chain in found {
            self.refer_as(&chain.names, chain.span, (chain.absolute, &Via::Path));
        }
        self.out.tally.unseen += self.out.references.len() - before;
    }
}

pub(super) fn to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}
