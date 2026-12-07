// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The join of the derived graphs of two parts of one profile, over the frozen TypeScript reply: part `domain` and part
//! `data`. In the reply of `data`, each import into `domain` is marked external (it lies outside that part's scan).

use archkeel_model::{Graph, JoinRefusal, Resolved};
use serde_json::json;

use crate::tests::shop_settings;

/// How a part reports an import whose target lies in another part's files.
pub(crate) enum Cross {
    /// The files are not narrowed away from the part: it holds every target.
    Holds,
    /// The target is external, with the module and package that the record already names.
    External,
    /// The target is external, and names this module and package (a module that no part holds).
    Elsewhere(&'static str, &'static str),
}

/// A record that names another module than the one that no part holds.
fn retarget(record: &mut serde_json::Value, cross: &Cross) {
    if let Cross::Elsewhere(module, package) = cross {
        record["data"]["target_module"] = json!(module);
        record["data"]["target_package"] = json!(package);
    }
}

/// The graph of the files below `root`; the imports into other roots follow `cross`.
pub(crate) fn part(root: &str, cross: Cross) -> Graph {
    let reply = crate::tests::reply_or_refusal(|value| {
        let keep = |file: &str| file.starts_with(&format!("{root}/"));
        let outside: Vec<String> = value["facts"]["imports"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|target| !target["file"].as_str().is_some_and(keep))
            .filter_map(|target| target["import_id"].as_str().map(str::to_owned))
            .collect();
        crate::directory_tree_tests::narrowed(value, root);
        if matches!(cross, Cross::Holds) {
            return;
        }
        let facts = &mut value["facts"];
        let mut packages = std::collections::BTreeMap::new();
        for section in facts["sections"].as_array_mut().into_iter().flatten() {
            if section["name"] != "imports" {
                continue;
            }
            let records = section["records"].as_array_mut().into_iter().flatten();
            for record in records.filter(|r| outside.iter().any(|id| r["id"] == *id)) {
                retarget(record, &cross);
                let id = record["id"].as_str().unwrap_or_default().to_owned();
                packages.insert(id, record["data"]["target_package"].clone());
            }
        }
        for target in facts["imports"].as_array_mut().into_iter().flatten() {
            let id = target["import_id"].as_str().unwrap_or_default().to_owned();
            if let Some(package) = packages.get(&id) {
                *target = json!({"import_id": id, "kind": "external", "package": package});
            }
        }
    })
    .expect("the part loads");
    Graph::derive(&reply, shop_settings().with_roots(vec![root.to_owned()]))
        .expect("the part derives")
}

fn pairs(graph: &Graph) -> Vec<(String, String)> {
    graph
        .edges(archkeel_model::Level::Module)
        .iter()
        .map(|edge| (edge.source().to_owned(), edge.target().to_owned()))
        .collect()
}

#[test]
fn an_import_into_another_part_becomes_a_local_edge_only_in_the_joined_graph() {
    let data = part("src/data", Cross::External);
    let domain = part("src/domain", Cross::Holds);
    let has_edge = |graph: &Graph| {
        pairs(graph).iter().any(|(from, to)| {
            from.starts_with("shop.src.data") && to.starts_with("shop.src.domain")
        })
    };
    assert!(
        !has_edge(&data),
        "alone, the data part sees no edge into domain"
    );
    let joined = Graph::join(vec![data, domain]).expect("the parts join");
    assert!(has_edge(&joined), "joined: {:?}", pairs(&joined));
    // The import is no external dependency any more: a rule that reads external imports must not see it.
    let across = |graph: &Graph| {
        graph
            .imports()
            .iter()
            .filter(|import| {
                import.source_module().starts_with("shop.src.data")
                    && import.target_module().starts_with("shop.src.domain")
            })
            .map(|import| import.resolved().clone())
            .collect::<Vec<_>>()
    };
    assert!(!across(&joined).is_empty());
    assert!(across(&joined)
        .iter()
        .all(|resolved| resolved == &Resolved::Local));
}

#[test]
fn an_import_into_no_part_stays_external_in_the_joined_graph() {
    let data = part("src/data", Cross::Elsewhere("nowhere.thing", "nowhere"));
    let domain = part("src/domain", Cross::Holds);
    let joined = Graph::join(vec![data, domain]).expect("the parts join");
    assert!(pairs(&joined).iter().all(
        |(from, to)| !(from.starts_with("shop.src.data") && to.starts_with("shop.src.domain"))
    ));
}

#[test]
fn a_module_held_by_two_parts_is_refused_by_name() {
    let one = part("src/domain", Cross::Holds);
    let two = part("src/domain", Cross::Holds);
    assert!(matches!(
        Graph::join(vec![one, two]),
        Err(JoinRefusal::DuplicateModule { .. })
    ));
}

#[test]
fn one_part_joins_to_itself_and_no_part_is_refused() {
    assert!(matches!(Graph::join(Vec::new()), Err(JoinRefusal::NoParts)));
    let alone = part("src/domain", Cross::Holds);
    let count = alone.modules().iter().count();
    let joined = Graph::join(vec![alone]).expect("one part");
    assert_eq!(joined.modules().iter().count(), count);
}
