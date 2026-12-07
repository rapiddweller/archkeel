// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The target of a call through a dependency of the manifest: the library of another workspace
//! crate, or a stated reason why the scan does not publish one (AD-3425).

use std::collections::BTreeSet;

use super::{qualified, Function, Functions, Uses};
use crate::attrs::model::{Proof, Usage};
use crate::crates::Workspace;
use crate::definitions::Call;
use crate::resolve::{classify, Found, Named};
use crate::scan::Via;
use crate::scan::{Concern, Scan};
use crate::std_macros;
use crate::tree::Module;

/// The crates in which a `macro_rules!` takes the name of a silent macro of `std` (`println`, `vec`):
/// the textual scope of a macro crosses files (`#[macro_use] mod`, `#[macro_use] extern crate`),
/// and `scan` reads one file, so the gate reads the whole crate.
pub(super) struct Silent {
    defining: BTreeSet<usize>,
    with_extern_crate: BTreeSet<usize>,
    any_defining: bool,
}

fn is_silent(name: &str) -> bool {
    std_macros::has(name, std_macros::NO_BIND)
}

impl Silent {
    pub(super) fn of(modules: &[Module]) -> Self {
        let mut found = Self {
            defining: BTreeSet::new(),
            with_extern_crate: BTreeSet::new(),
            any_defining: false,
        };
        for module in modules {
            if module
                .scan
                .macro_defs
                .iter()
                .any(|def| is_silent(&def.name))
            {
                found.defining.insert(module.crate_index);
                found.any_defining = true;
            }
            if !module.scan.extern_crates.is_empty() {
                found.with_extern_crate.insert(module.crate_index);
            }
        }
        found
    }

    /// A macro of this crate, or of a crate that it takes with `extern crate`, can shadow a silent
    /// macro of `std`. Another crate cannot reach the macros of this one without `extern crate`.
    fn shadows_in(&self, crate_index: usize) -> bool {
        self.defining.contains(&crate_index)
            || (self.any_defining && self.with_extern_crate.contains(&crate_index))
    }
}

const STD_DERIVES: [&str; 9] = [
    "Debug",
    "Clone",
    "Copy",
    "PartialEq",
    "Eq",
    "Hash",
    "PartialOrd",
    "Ord",
    "Default",
];

/// A derive of a trait of `std` adds impls and an attribute `test` only marks a function: neither
/// can add a module. Any other derive or attribute macro is not read, and a name that a `use`
/// rebinds is not the one of `std`.
fn adds_no_module(concern: &Concern, scan: &Scan) -> bool {
    let (list, usage): (&[&str], &Usage) = match &concern.proof {
        Some(Proof::Derive(usage)) => (&STD_DERIVES, usage),
        Some(Proof::Attribute(usage)) => (&["test", "derive"], usage),
        _ => return false,
    };
    let [name] = &usage.path[..] else {
        return false;
    };
    list.contains(&name.as_str())
        && !scan.references.iter().any(
            |reference| matches!(&reference.via, Via::Use { binding: Some(bound), .. } if bound == name),
        )
}

/// What in this file or crate can bind the name of a dependency, the producer cannot prove
/// otherwise, and `scan.shadows` does not hold: a glob import, a macro call that is no silent macro
/// of `std`, a `macro_rules!` of the crate or a `use` that takes the name of a silent `std` macro
/// (the local one shadows it), and an attribute or derive that can add items.
fn names_can_hide(module: &Module, silent: &Silent) -> Option<&'static str> {
    let scan = &module.scan;
    let glob = scan
        .references
        .iter()
        .any(|reference| matches!(reference.via, Via::Glob { .. }));
    if glob {
        return Some("A glob import in this file can bind the name of the dependency");
    }
    let takes_std_name = silent.shadows_in(module.crate_index)
        || scan.references.iter().any(|reference| {
            matches!(&reference.via, Via::Use { binding: Some(name), .. } if is_silent(name))
        });
    if scan.module_macros || scan.body_macros || takes_std_name {
        return Some("A macro in this crate can bind the name of the dependency");
    }
    scan.concerns
        .iter()
        .any(|concern| !adds_no_module(concern, scan))
        .then_some(
            "An attribute or derive in this file can add items that bind the dependency name",
        )
}

/// The function that a path names in the library of another workspace crate. The first name must
/// be a dependency of the manifest that the scan can prove, with no local name over it, and the
/// crate name must be unique; a function that the library only re-exports stays unresolved.
pub(super) fn outside<'a, 'm>(
    module: &'m Module,
    call: &Call,
    (functions, uses, (workspace, silent)): (&'a Functions<'m>, &Uses<'_>, (&Workspace, &Silent)),
) -> Outside<'a, 'm> {
    let Some(krate) = workspace.crates.get(module.crate_index) else {
        return Outside::Absent;
    };
    let Some(head) = call.path.first() else {
        return Outside::Absent;
    };
    let written: Vec<String> = match uses.get(&(Vec::as_slice(&call.scope), head.as_str())) {
        Some(Some(path)) => path.iter().chain(&call.path[1..]).cloned().collect(),
        Some(None) => return Outside::Absent,
        None => call.path.clone(),
    };
    let [first, names @ ..] = &written[..] else {
        return Outside::Absent;
    };
    let Some(Found::Edge(Named::Package(_))) = classify(first, krate, &module.scan.shadows, false)
    else {
        return Outside::Absent;
    };
    if names.is_empty() {
        return Outside::Absent;
    }
    // From here the first name is a dependency of the manifest: a withheld target says why.
    if module.scan.conditional_bindings.contains(head) {
        return Outside::Withheld("A conditional use can bind the name of the dependency");
    }
    if let Some(reason) = names_can_hide(module, silent) {
        return Outside::Withheld(reason);
    }
    let Some((index, root)) = workspace.dependency_library(krate, first) else {
        return Outside::Withheld(
            "The dependency is not one scanned library at the directory that the manifest writes",
        );
    };
    functions
        .get(&(index, root.module.clone(), qualified(&root.module, names)))
        .map_or(Outside::Absent, Outside::Found)
}

/// What a path through a dependency of the manifest gives.
pub(super) enum Outside<'a, 'm> {
    Found(&'a Function<'m>),
    /// The scan cannot prove the target: the reason is published, never a guess.
    Withheld(&'static str),
    Absent,
}
