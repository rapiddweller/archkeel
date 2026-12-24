// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prove that a call of a macro outside the `macro_rules!` of the workspace expands to code that
//! names no module of the crate except through the call tokens (#1371, AD-662). The scan reads
//! the tokens of such a call as code of the file; it never reads the expansion. A procedural
//! macro, or a `macro_rules!` of a crate outside the scan, can write any path, and rustc resolves
//! a `crate::` path of a `macro_rules!` body in the crate of the call. So only two kinds of macro
//! are proved, each by the same namespace proof as a derive (AD-535, L-117):
//!
//! - a macro of the standard library, by its plain name from the prelude or by a `std`, `core`
//!   or `alloc` path;
//! - a reviewed `macro_rules!` of a registry crate at a locked version, whose arms write only
//!   `$crate` and `::core` paths and the call tokens.

use std::collections::BTreeSet;

use crate::attrs::model::Usage;
use crate::builder::Builder;
use crate::derive_identity::{namespace, registry};
use crate::derive_imports::Local;
use crate::modules::Index;
use crate::scan::{MacroCall, Via};
use crate::site::Site;
use crate::std_macros;
use crate::tree::Module;
use crate::type_reach_macros::Place;
use crate::workspace::Workspace;

/// Written module, evidence and path of a compiler-bound external invocation.
pub(crate) type CompiledMacros<'a> = BTreeSet<(&'a str, &'a str, &'a str)>;

/// The call of the plain name `name` that a body makes at the place of `call`.
pub(crate) fn inner(call: &MacroCall, name: &str) -> MacroCall {
    MacroCall {
        name: name.to_owned(),
        path: vec![name.to_owned()],
        absolute: false,
        ..call.clone()
    }
}

impl Builder {
    /// A call whose expansion the scan does not read gives a gap in its module.
    pub(crate) fn unread_call(
        &mut self,
        (workspace, index, modules): (&Workspace, &Index<'_>, &[Module]),
        local: &Local<'_>,
        call: &MacroCall,
        compiled: &CompiledMacros<'_>,
    ) {
        let module = local.module;
        // As for hand-written code, the platform row covers the file (AD-2406).
        if (self.examined_macros.as_ref()).is_some_and(|calls| calls.unopened.contains(&module.rel))
        {
            return;
        }
        // The name of the macro settles the call tokens. Only the compiler shows what the body adds (#3053).
        let examined = self.examined_macros.as_ref().is_none_or(|calls| {
            calls
                .read
                .contains(&(module.rel.clone(), call.site.line, call.site.column))
        });
        if examined && proven(workspace, index, local, call, modules) {
            return;
        }
        let evidence = self.cite(&module.rel, &call.site);
        let source = std::iter::once(module.module.as_str())
            .chain(call.scope.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(".");
        let path = call.path.join("::");
        let written = if call.absolute {
            format!("::{path}")
        } else {
            path.clone()
        };
        if examined && compiled.contains(&(source.as_str(), evidence.as_str(), written.as_str())) {
            return;
        }
        // As for an attribute macro: the gap names the source, and the target is unseen.
        let reason =
            format!("The macro {path}! is no macro_rules! of the workspace: the scan does not read its expansion");
        self.pair_gap(&reason, &evidence, &source, "");
    }
}

impl Builder {
    /// The compiler lists calls that no syntax site shows, such as a macro in the argument of an attribute.
    pub(crate) fn unread_expansions(&mut self, modules: &[Module]) {
        let Some(calls) = self.examined_macros.take() else {
            return;
        };
        for place in &calls.unread {
            self.unread_place(modules, place);
        }
    }

    fn unread_place(&mut self, modules: &[Module], place: &Place) {
        let (file, line, column) = place;
        let reason = "A macro call that the syntax scan does not list was not read completely";
        let holders = holders(modules, file);
        if holders.is_empty() {
            // For example, a macro writes the `include!`. The gap names no module and holds each rule.
            self.gap(&format!("{reason}: {file}:{line}"), None, "");
        }
        for (module, include) in holders {
            // The included file can be no input of the scan. The `include!` line is always one.
            if let Some(include) = include {
                let evidence = self.cite(&module.rel, include);
                let reason = format!("{reason}: {file}:{line}");
                self.pair_gap(&reason, &evidence, &module.module, "");
                continue;
            }
            let mut sites = module.scan.macro_calls.iter().map(|call| &call.site);
            let listed = sites.find(|site| (site.line, site.column) == (*line, *column));
            let unlisted = Site {
                line: *line,
                column: *column,
                end_line: *line,
                excerpt: String::new(),
            };
            let evidence = self.cite(file, listed.unwrap_or(&unlisted));
            // `unread_call` states the gap of a listed call, if the scan knows the outside macro.
            if !self.has_pair_gap(&evidence) {
                let reason = listed.map_or(reason, |_| "A macro call was not read completely");
                self.pair_gap(reason, &evidence, &module.module, "");
            }
        }
    }
}

/// The modules that can open the file: its own module, and each `include!` of it. For any other file, each
/// `include!` whose path the scan cannot read.
fn holders<'a>(modules: &'a [Module], file: &str) -> Vec<(&'a Module, Option<&'a Site>)> {
    let including = |wanted: Option<&str>| -> Vec<_> {
        (modules.iter())
            .flat_map(|module| {
                (module.scan.included(&module.rel)).map(move |(rel, site)| (module, rel, site))
            })
            .filter(|(_, rel, _)| rel.as_deref() == wanted)
            .map(|(module, _, site)| (module, Some(site)))
            .collect()
    };
    let mut known = including(Some(file));
    known.extend((modules.iter().filter(|module| module.rel == file)).map(|module| (module, None)));
    if known.is_empty() {
        return including(None);
    }
    known
}

/// True when the call names a macro of `STD` or `REGISTRY`, and its tokens hold no `impl`.
pub(crate) fn proven(
    workspace: &Workspace,
    index: &Index<'_>,
    local: &Local<'_>,
    call: &MacroCall,
    modules: &[Module],
) -> bool {
    let module = local.module;
    let Some(krate) = workspace.crates.get(module.crate_index) else {
        return false;
    };
    if call.writes_impl || !module.scan.extern_crates.is_empty() {
        return false;
    }
    let usage = Usage {
        path: call.path.clone(),
        absolute: call.absolute,
        complete: true,
        json_extension: false,
        block: call.block,
        prelude: call.prelude,
    };
    let sysroot = |root: &str| {
        ["std", "core", "alloc"].contains(&root)
            && !module.scan.names.contains(root)
            && !krate.manifest.dependencies.contains_key(root)
    };
    match call.path.as_slice() {
        [name] if std_macros::has(name.as_str(), std_macros::PATHS_ONLY) && !call.absolute => {
            // A function or a type of the name is in another namespace: only a `use`, a
            // `macro_rules!` of the crate, an `extern crate` or a glob can bind the macro.
            let bound = (module.scan.references.iter()).any(|reference| {
                matches!(&reference.via, Via::Use { binding: Some(bound), .. } if bound == name)
            });
            let defined = modules.iter().any(|other| {
                other.crate_index == module.crate_index
                    && other.scan.macro_defs.iter().any(|def| &def.name == name)
            });
            !bound
                && !defined
                && namespace(workspace, index, local, &call.scope, &usage, name, modules)
        }
        [root, name] if std_macros::has(name.as_str(), std_macros::PATHS_ONLY) && sysroot(root) => {
            true
        }
        _ => registry(workspace, local, &call.scope, &usage),
    }
}

#[cfg(test)]
#[path = "../tests/unit/macro_identity_tests.rs"]
mod tests;
