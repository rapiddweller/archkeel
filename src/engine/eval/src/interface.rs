// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Import violations of the public interface (AD-428) and publications outside it (AD-608),
//! including direct undeclared public definitions on a component's public surface.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use archkeel_contract::{Component, InterfaceBoundary, PublicItemKind, Rule};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{owner_of, Hygiene, Import, Model, Module, ModuleId, PublicItem, Reason};

use crate::cited::Cited;
use crate::crossing::{published_names, published_path, publishes_nothing};
use crate::violation::{Check, Published, Violation};

pub(crate) fn check(
    id: &str,
    rule: &InterfaceBoundary,
    full_rule: &Rule,
    model: &Model,
    scope: &crate::proof::Scope,
) -> (Check, Vec<Reason>) {
    let (crossings, written_holds) = crate::written_coverage::assess_crossings(
        model,
        full_rule,
        scope,
        crate::provider_door::interface_crossings(model, rule),
    );
    let mut violations: Vec<Violation> = crossings
        .into_iter()
        .filter(|c| c.permission.verdict() == Some(false))
        .map(|c| {
            let (vid, rule_id, cited) = Cited::of(id, c.import);
            Violation::PrivateImport {
                id: vid,
                rule: rule_id,
                cited,
                source_component: c.source.label().as_text().to_owned(),
                target_component: c.target.label().as_text().to_owned(),
                symbol: c.import.symbol().map(str::to_owned),
                target_has_public: !publishes_nothing(c.target),
            }
        })
        .collect();
    let mut published_keys: BTreeSet<(String, String)> = BTreeSet::new();
    // AD-608: a name that a re-export publishes outside its package and `public` does not list.
    for p in crate::provider_door::interface_publications(model, rule)
        .into_iter()
        .filter(|p| p.name_known && !p.listed)
    {
        published_keys.insert((p.import.source_module().to_owned(), p.name.to_owned()));
        violations.push(Violation::publication(
            id,
            p.component.label().as_text(),
            p.name,
            p.import,
        ));
    }
    let mut holds = Vec::new();
    direct_publications(id, model, &mut published_keys, &mut violations, &mut holds);
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    (Check { violations, holds }, written_holds)
}

fn direct_publications(
    id: &str,
    model: &Model,
    published_keys: &mut BTreeSet<(String, String)>,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
) {
    let modules: BTreeMap<&str, (ModuleId, &Module)> = model
        .graph()
        .module_rows()
        .map(|(module_id, module)| (module.name(), (module_id, module)))
        .collect();
    if missing_symbol_evidence(model, &modules) {
        holds.push(Reason::Hygiene(Hygiene::new(
            GapKind::InterfaceUndeclared,
            "symbol evidence is missing for direct public interface check".to_owned(),
        )));
    }
    let Some(items) = model.graph().published() else {
        return;
    };
    let reexports = reexport_index(model.graph().imports());
    for item in items {
        check_direct_item(
            (id, model, &modules, &reexports),
            item,
            published_keys,
            violations,
            holds,
        );
    }
}

type ReexportIndex<'m> = HashMap<(&'m str, &'m str), Vec<&'m Import>>;

fn reexport_index(imports: &[Import]) -> ReexportIndex<'_> {
    let mut index: ReexportIndex<'_> = HashMap::new();
    for import in imports {
        if let Some(symbol) = import.symbol() {
            index
                .entry((import.source_module(), symbol))
                .or_default()
                .push(import);
        }
    }
    index
}

fn missing_symbol_evidence(model: &Model, modules: &BTreeMap<&str, (ModuleId, &Module)>) -> bool {
    for (&name, &(module_id, _)) in modules {
        let Some(_) = owner_of(model, name).and_then(|id| model.component_by_id(id)) else {
            continue;
        };
        let Some(evidence) = model.graph().evidence_of(name) else {
            continue;
        };
        if evidence.observed().analysis().public_symbols
            && !evidence.is_joined()
            && evidence.symbol_count(module_id).is_none()
        {
            return true;
        }
    }
    false
}

fn check_direct_item(
    (id, model, modules, reexports): (
        &str,
        &Model,
        &BTreeMap<&str, (ModuleId, &Module)>,
        &ReexportIndex<'_>,
    ),
    item: &PublicItem,
    published_keys: &mut BTreeSet<(String, String)>,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
) {
    let Some(cid) = owner_of(model, &item.module) else {
        return;
    };
    let Some(component) = model.component_by_id(cid) else {
        return;
    };
    if published_path(component, &item.module, Some(&item.name), false, true)
        || reexports_published_item(model, cid, component, reexports, item)
    {
        return;
    }
    let Some(&(_, module)) = modules.get(item.module.as_str()) else {
        return;
    };
    if !is_externally_public(component, module, item) {
        return;
    }
    if !item.named {
        holds.push(Reason::Hygiene(Hygiene::new(
            GapKind::InterfaceUndeclared,
            format!(
                "{} defines an unread public item outside the declared interface",
                item.module
            ),
        )));
        return;
    }
    if published_keys.insert((item.module.clone(), item.name.clone())) {
        violations.push(direct_publication_violation(
            id,
            component.label().as_text(),
            item,
        ));
    }
}

/// True when an alias item (e.g., a Python `__all__` re-export in `__init__.py`) re-exports a
/// symbol of the same component that is already declared on `component`'s public interface.
fn reexports_published_item(
    model: &Model,
    cid: archkeel_model::ComponentId,
    component: &Component,
    imports_by_source_symbol: &HashMap<(&str, &str), Vec<&Import>>,
    item: &PublicItem,
) -> bool {
    if !matches!(item.kind, PublicItemKind::Alias | PublicItemKind::Binding) {
        return false;
    }
    imports_by_source_symbol
        .get(&(item.module.as_str(), item.name.as_str()))
        .is_some_and(|imports| {
            imports.iter().any(|import| {
                owner_of(model, import.target_module()) == Some(cid)
                    && published_path(
                        component,
                        import.target_module(),
                        import.symbol(),
                        false,
                        true,
                    )
            })
        })
}

/// True when a top-level `visibility == "public"` symbol sits on an explicit external publication
/// boundary: in Rust, a `pub` item defined at a library crate root (`lib.rs`, closing AD-608); in
/// Python, an item explicitly listed in `__all__` on the component's root package or a declared
/// public module (internal subpackages and modules without `__all__` remain governed by
/// cross-component import checks under AD-504).
fn is_externally_public(component: &Component, module: &Module, item: &PublicItem) -> bool {
    let file = module.file();
    if file.ends_with(".rs") {
        return file == "lib.rs" || file.ends_with("/lib.rs");
    }
    if file.ends_with(".py") {
        let root_init = component.path().as_deref().is_some_and(|dir| {
            if dir.is_empty() {
                file == "__init__.py"
            } else {
                file.strip_prefix(dir) == Some("/__init__.py")
            }
        });
        let on_boundary = root_init || published_names(component, &item.module).next().is_some();
        return on_boundary && module.exports().iter().any(|name| name == &item.name);
    }
    false
}

fn direct_publication_violation(rule: &str, component: &str, item: &PublicItem) -> Violation {
    let id = stable_id(
        "VIO",
        &[
            Part::Text(rule),
            Part::Text(&item.fact_id),
            Part::Text(&item.name),
        ],
    );
    Violation::Publication(Box::new(Published {
        id,
        rule: rule.to_owned(),
        cited: Cited {
            possible: false,
            import: Some(item.fact_id.clone()),
            source_module: item.module.clone(),
            target_module: item.module.clone(),
            source_component: None,
            target_component: None,
            evidence: item.evidence.clone(),
        },
        name: item.name.clone(),
        component: component.to_owned(),
    }))
}

#[cfg(test)]
#[path = "../tests/unit/interface_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/interface_empty_tests.rs"]
mod empty_tests;
