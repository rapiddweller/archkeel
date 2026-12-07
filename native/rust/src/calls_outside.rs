// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The target of a call through a dependency of the manifest: the library of another workspace
//! crate, or a stated reason why the scan does not publish one (AD-3425).

use super::{qualified, Function, Functions, Uses};
use crate::crates::Workspace;
use crate::definitions::Call;
use crate::resolve::{classify, Found, Named};
use crate::scan::Via;
use crate::std_macros;
use crate::tree::Module;

/// What in this file can bind the name of a dependency to something else, the producer cannot
/// prove otherwise, and `scan.shadows` does not hold: a glob import, a macro call that is no silent
/// macro of `std`, a local `macro_rules!` or a `use` that takes the name of a silent `std` macro
/// (the local one then shadows it), and an attribute or derive that can add items.
fn names_can_hide(module: &Module) -> Option<&'static str> {
    let scan = &module.scan;
    let silent = |name: &str| std_macros::has(name, std_macros::NO_BIND);
    let glob = scan
        .references
        .iter()
        .any(|reference| matches!(reference.via, Via::Glob { .. }));
    if glob {
        return Some("A glob import in this file can bind the name of the dependency");
    }
    let takes_std_name = scan.macro_defs.iter().any(|def| silent(&def.name))
        || scan.references.iter().any(|reference| {
            matches!(&reference.via, Via::Use { binding: Some(name), .. } if silent(name))
        });
    if scan.module_macros || scan.body_macros || takes_std_name {
        return Some("A macro in this file can bind the name of the dependency");
    }
    (!scan.concerns.is_empty()).then_some(
        "An attribute or derive in this file can add items that bind the dependency name",
    )
}

/// The function that a path names in the library of another workspace crate. The first name must
/// be a dependency of the manifest that the scan can prove, with no local name over it, and the
/// crate name must be unique; a function that the library only re-exports stays unresolved.
pub(super) fn outside<'a, 'm>(
    module: &'m Module,
    call: &Call,
    (functions, uses, workspace): (&'a Functions<'m>, &Uses<'_>, &Workspace),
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
    if let Some(reason) = names_can_hide(module) {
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
