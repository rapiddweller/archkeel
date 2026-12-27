// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The modules whose edges stay open because a macro of the workspace can write a path there.
//! The scan expands no macro, so a mark compares written names and never gives a target (AD-4107).

use std::collections::BTreeSet;

use crate::builder::Builder;
use crate::definitions::CallSyntax;
use crate::scan::{Site, Via};
use crate::tree::Module;

/// The macros whose body `holds` something, also through a macro that the body names. A `use` that
/// gives such a macro another name adds that name.
pub(crate) fn macros_that<'a>(
    modules: &'a [Module],
    holds: impl Fn(&BTreeSet<String>, bool) -> bool,
) -> BTreeSet<&'a str> {
    let defs = || modules.iter().flat_map(|module| &module.scan.macro_defs);
    let first = defs().filter(|def| holds(&def.words, def.writes_path));
    let mut found: BTreeSet<_> = first.map(|def| def.name.as_str()).collect();
    loop {
        let before = found.len();
        let names = |def: &&crate::scan::MacroDef| def.words.iter().any(|w| found.contains(&**w));
        let more: Vec<_> = defs().filter(names).map(|def| def.name.as_str()).collect();
        found.extend(more);
        rename(modules, &mut found);
        if found.len() == before {
            return found;
        }
    }
}

/// Adds each name that a `use` gives to one of the macros.
fn rename<'a>(modules: &'a [Module], found: &mut BTreeSet<&'a str>) {
    loop {
        let before = found.len();
        for reference in modules.iter().flat_map(|module| &module.scan.references) {
            if let (Via::Use { binding, .. }, Some(last)) = (&reference.via, reference.names.last())
            {
                if found.contains(last.as_str()) {
                    found.extend(binding.as_deref());
                }
            }
        }
        if found.len() == before {
            return;
        }
    }
}

impl Builder {
    /// Compiler facts read each expansion, so only a scan without them needs a mark.
    pub(crate) fn macro_marks(&mut self, modules: &[Module]) {
        if self.facts_missing.is_none() {
            return;
        }
        let scans = || modules.iter().map(|module| &module.scan);
        let declared = scans().flat_map(|scan| &scan.procedural_macros);
        let mut procedural: BTreeSet<_> = declared.map(String::as_str).collect();
        rename(modules, &mut procedural);
        let uses = |words: &BTreeSet<String>| words.iter().any(|word| procedural.contains(&**word));
        let writes = macros_that(modules, |words, path| path || uses(words));
        for module in modules {
            let scan = &module.scan;
            // The body of a macro of this module gives its paths to this module already.
            let own = |name: &str| {
                let mut defs = scan.macro_defs.iter().filter(|def| def.name == name);
                defs.any(|def| !def.open_path && !uses(&def.words))
            };
            let calls = scan.call_sites().iter().chain(&scan.calls.in_macros);
            let called = calls.filter_map(|call| match &call.syntax {
                CallSyntax::Macro(Some(name)) => Some((name, &call.site)),
                _ => None,
            });
            let called = called.filter(|(name, _)| {
                procedural.contains(name.as_str()) || (writes.contains(name.as_str()) && !own(name))
            });
            let applied = scan.applied.iter().map(|(name, site)| (name, site));
            let used = applied.filter(|(name, _)| procedural.contains(name.as_str()));
            for (name, site) in called.chain(used) {
                self.macro_mark(module, name, site);
            }
        }
    }

    fn macro_mark(&mut self, module: &Module, name: &str, site: &Site) {
        let reason =
            format!("The workspace macro {name} can write a path, and the scan does not expand it");
        let evidence = self.cite(&module.rel, site);
        let at = (reason.as_str(), module.module.as_str());
        self.edges_gap(at, &[&module.module], Some(&evidence));
    }
}

#[cfg(test)]
#[path = "../tests/unit/macro_marks_tests.rs"]
mod tests;
