// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The symbol declarations and the sites of the admitted modules of one survey.

use std::collections::HashSet;

use archkeel_facts::envelope::Target;
use archkeel_facts::vocab::Use;
use archkeel_facts::{Record, SymbolFact};

use super::binders::Binders;
use super::bound::Bound;
use super::{declared, imports};
use crate::module::{EvidenceMap, Module};

pub(super) struct Symbols<'a> {
    pub(super) context: declared::Context<'a>,
    pub(super) records: Vec<Record<SymbolFact>>,
    pub(super) sites: declared::found::Sites,
    pub(super) code: declared::found::CodeBodies,
    pub(super) slots: declared::found::ClassSlots<'a>,
}

impl Symbols<'_> {
    pub(super) fn note_method_writes(&mut self) {
        let writes = self
            .sites
            .references
            .iter()
            .map(|site| &site.data)
            .filter(|data| data.use_ == Use::Write);
        let written: HashSet<_> = writes.clone().flat_map(|data| &data.targets).collect();
        let open: HashSet<_> = writes
            .filter_map(|data| data.open_member.as_ref())
            .collect();
        let methods = self
            .records
            .iter_mut()
            .filter(|record| matches!(record.payload(), SymbolFact::Method(_)));
        for method in methods.filter_map(Record::callable_mut) {
            if written.contains(&method.qualified_name) || open.contains(&method.name) {
                method.source_member_binding_static = Some(false);
            }
        }
    }
}

/// Build declarations and sites only for admitted modules (AD-518, AD-520).
pub(super) fn declarations<'a>(
    (modules, binders, bounds): (&'a [Module], &'a [Binders], &[Bound]),
    kinds: declared::Project,
    imports: &imports::Collected,
    (targets, written): (&[Target], &HashSet<String>),
    (lazy_314, code_index): (bool, bool),
    evidence: &mut EvidenceMap,
) -> Symbols<'a> {
    let pytest = code_index.then(|| declared::pytest::Imports::of(&imports.records, targets));
    let by_module = declared::shapes::imports_by_module(&imports.records);
    let mut found = Vec::new();
    for (index, ((module, binders), bound)) in modules.iter().zip(binders).zip(bounds).enumerate() {
        let scan = (&mut *evidence, &kinds, pytest.as_ref());
        let names = declared::shapes::module_names(module, binders, bound, &by_module, imports);
        let mut item = declared::records(module, binders, bound, lazy_314, scan, &names);
        item.index = index;
        found.push(item);
    }
    let context = declared::Context::collect(
        (modules, binders),
        (&found, &kinds),
        imports,
        (targets, written),
    );
    declared::classify_aliases(&mut found, &context, modules, bounds);
    let mut sites = declared::found::Sites::default();
    let mut code = declared::found::CodeBodies::default();
    let mut slots = declared::found::ClassSlots::new();
    for item in &mut found {
        slots.extend(std::mem::take(&mut item.slots));
        sites.extend(declared::site_records(
            (&modules[item.index], &binders[item.index]),
            &item.sources,
            item.code.as_mut(),
            &context,
            !written.contains(&modules[item.index].name),
            evidence,
        ));
        if let Some(bodies) = item.code.take() {
            code.sites.extend(bodies.sites);
            code.symbols.extend(bodies.symbols);
        }
    }
    Symbols {
        records: found.into_iter().flat_map(|item| item.records).collect(),
        sites,
        code,
        context,
        slots,
    }
}
