// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Import violations of the public interface (AD-428) and publications outside it (AD-608),
//! including direct undeclared public definitions on a component's public surface.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{Component, InterfaceBoundary, PublicItemKind};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{owner_of, Hygiene, Model, Module, ModuleId, PublicItem, Reason};

use crate::crossing::{published_names, published_path, publishes_nothing};
use crate::violation::{Check, Cited, Published, Violation};

pub(crate) fn check(id: &str, rule: &InterfaceBoundary, model: &Model) -> Check {
    let mut violations: Vec<Violation> = crate::provider_door::interface_crossings(model, rule)
        .into_iter()
        .filter(|c| c.permission == Some(false))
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
    Check { violations, holds }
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
    for item in items {
        check_direct_item(id, model, &modules, item, published_keys, violations, holds);
    }
}

fn missing_symbol_evidence(model: &Model, modules: &BTreeMap<&str, (ModuleId, &Module)>) -> bool {
    for (&name, &(module_id, _)) in modules {
        let Some(component) = owner_of(model, name).and_then(|id| model.component_by_id(id)) else {
            continue;
        };
        if publishes_nothing(component) {
            continue;
        }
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
    id: &str,
    model: &Model,
    modules: &BTreeMap<&str, (ModuleId, &Module)>,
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
        || reexports_published_item(model, cid, component, item)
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
    item: &PublicItem,
) -> bool {
    if !matches!(item.kind, PublicItemKind::Alias | PublicItemKind::Binding) {
        return false;
    }
    model.graph().imports().iter().any(|import| {
        import.source_module() == item.module
            && import.symbol() == Some(item.name.as_str())
            && owner_of(model, import.target_module()) == Some(cid)
            && published_path(
                component,
                import.target_module(),
                import.symbol(),
                false,
                true,
            )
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
            import: item.fact_id.clone(),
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
mod tests {
    use archkeel_contract::testing::{node, tree};
    use archkeel_facts::data::{CallableData, Declared};
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
    use archkeel_facts::nested::VisibilityDetail;
    use archkeel_facts::record::Record;
    use archkeel_facts::sections::Section;
    use archkeel_facts::vocab::{Area, EvidenceClass};
    use archkeel_facts::SymbolFact;
    use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings};
    use serde_json::json;

    use crate::evidence_scope_tests::{base_reply, evidence_for, CONTRACT_PATH};
    use crate::rule_kind_tests::rule;
    use crate::tree_tests::verdict;
    use crate::violation::Violation;

    fn rust_fn(
        id: &str,
        module: &str,
        name: &str,
        visibility: &str,
        basis: &str,
        evd: &str,
    ) -> Record<SymbolFact> {
        let header = Declared {
            module: ModuleName::new(module),
            package: PackageName::new("native"),
            name: name.to_owned(),
            qualified_name: format!("{module}.{name}"),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: VisibilityDetail {
                basis: basis.to_owned(),
                kind: visibility.to_owned(),
                spelling: visibility.to_owned(),
            },
        };
        Record {
            id: FactId::new(id),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{module}.{name} declaration"),
            subjects: vec![format!("{module}.{name}")],
            evidence_ids: vec![EvidenceId::new(evd)],
            fact_ids: Vec::new(),
            data: SymbolFact::Function(CallableData::declared(header, None)),
        }
    }

    fn eval_rust_boundary(symbols: Vec<Record<SymbolFact>>) -> Vec<crate::Outcome> {
        let mut root = node("sys");
        root["rules"] = json!([rule("BOUNDARY", "interface_boundary", json!({}))]);
        let mut provider = node("provider");
        provider["provides"] = json!([{
            "id": "api",
            "operations": [{"name": "charge", "binding": "native.provider:charge"}]
        }]);
        let root_bytes = root.to_string().into_bytes();
        let built = tree(&[("", root), ("crates/provider", provider)]).expect("tree");
        let mut reply = base_reply(
            Profile::Rust,
            "crates",
            &[
                (
                    "FILE-lib",
                    "crates/provider/src/lib.rs",
                    "native.provider",
                    "native",
                ),
                (
                    "FILE-int",
                    "crates/provider/src/internal.rs",
                    "native.provider.internal",
                    "native",
                ),
            ],
        );
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-fn", "crates/provider/src/lib.rs"));
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-int", "crates/provider/src/internal.rs"));
        reply
            .facts
            .sections
            .retain(|section| !matches!(section, Section::Symbols(_)));
        reply.facts.sections.push(Section::Symbols(symbols));
        let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
        let settings = Settings::new(
            "native".to_owned(),
            Profile::Rust.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["crates".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes);
        let graph = Graph::derive_for(
            &ingested,
            settings,
            &Needs::from_reasons([Need::InterfaceBoundary]),
            Default::default(),
        )
        .expect("graph");
        let model = Model::of_directories(built.comparison(), graph, None)
            .map_err(|r| r.1)
            .expect("model");
        crate::evaluate(&model, None)
    }

    /// CE1: unimported `pub fn extra_undeclared()` in `provider/src/lib.rs` MUST FAIL `BOUNDARY`,
    /// while `pub(crate)` in `lib.rs` and `pub fn` in a private submodule (`internal.rs`) PASS,
    /// and an unread macro-generated public item holds `UNKNOWN` (never false PASS).
    #[test]
    fn ce1_rust_direct_crate_root_pub_fails_and_internal_or_package_vis_passes() {
        let with_extra = eval_rust_boundary(vec![
            rust_fn(
                "SYM-1",
                "native.provider",
                "charge",
                "public",
                "declared",
                "EVD-fn",
            ),
            rust_fn(
                "SYM-2",
                "native.provider",
                "extra_undeclared",
                "public",
                "declared",
                "EVD-fn",
            ),
        ]);
        assert_eq!(verdict(&with_extra, "BOUNDARY").0, "FAIL");
        let names: Vec<String> = with_extra
            .iter()
            .flat_map(|o| o.violations())
            .filter_map(|v| match v {
                Violation::Publication(p) => Some(format!("{}:{}", p.cited.source_module, p.name)),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["native.provider:extra_undeclared"]);

        let clean = eval_rust_boundary(vec![
            rust_fn(
                "SYM-1",
                "native.provider",
                "charge",
                "public",
                "declared",
                "EVD-fn",
            ),
            rust_fn(
                "SYM-2",
                "native.provider",
                "crate_only",
                "package",
                "declared",
                "EVD-fn",
            ),
            rust_fn(
                "SYM-3",
                "native.provider.internal",
                "helper",
                "public",
                "declared",
                "EVD-int",
            ),
        ]);
        assert_eq!(verdict(&clean, "BOUNDARY").0, "PASS");

        let unread_macro = eval_rust_boundary(vec![
            rust_fn(
                "SYM-1",
                "native.provider",
                "charge",
                "public",
                "declared",
                "EVD-fn",
            ),
            rust_fn(
                "SYM-2",
                "native.provider",
                "$n",
                "public",
                "macro_call",
                "EVD-fn",
            ),
        ]);
        assert_eq!(verdict(&unread_macro, "BOUNDARY").0, "UNKNOWN");
    }

    /// Empty public interface negative control: a component with NO declared `provides`/`public`
    /// publishes nothing, so an externally reachable `pub fn` at `lib.rs` MUST FAIL `BOUNDARY`.
    #[test]
    fn empty_public_interface_rejects_externally_reachable_pub_item() {
        let mut root = node("sys");
        root["rules"] = json!([rule("BOUNDARY", "interface_boundary", json!({}))]);
        let internal = node("internal_crate");
        let root_bytes = root.to_string().into_bytes();
        let built = tree(&[("", root), ("crates/internal", internal)]).expect("tree");
        let mut reply = base_reply(
            Profile::Rust,
            "crates",
            &[(
                "FILE-lib",
                "crates/internal/src/lib.rs",
                "native.internal",
                "native",
            )],
        );
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-fn", "crates/internal/src/lib.rs"));
        reply
            .facts
            .sections
            .retain(|section| !matches!(section, Section::Symbols(_)));
        reply.facts.sections.push(Section::Symbols(vec![rust_fn(
            "SYM-1",
            "native.internal",
            "leaked_op",
            "public",
            "declared",
            "EVD-fn",
        )]));
        let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
        let settings = Settings::new(
            "native".to_owned(),
            Profile::Rust.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["crates".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes);
        let graph = Graph::derive_for(
            &ingested,
            settings,
            &Needs::from_reasons([Need::InterfaceBoundary]),
            Default::default(),
        )
        .expect("graph");
        let model = Model::of_directories(built.comparison(), graph, None)
            .map_err(|r| r.1)
            .expect("model");
        let out = crate::evaluate(&model, None);
        assert_eq!(verdict(&out, "BOUNDARY").0, "FAIL");
        let leaked: Vec<String> = out
            .iter()
            .flat_map(|o| o.violations())
            .filter_map(|v| match v {
                Violation::Publication(p) => Some(format!("{}:{}", p.cited.source_module, p.name)),
                _ => None,
            })
            .collect();
        assert_eq!(leaked, ["native.internal:leaked_op"]);
    }
}
