// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Marker-6 assembly (S2a): the valid tree and one negative control for each semantic rule.

use super::*;
use crate::node6_parse::NODE6_SCHEMA;
use serde_json::{json, Value};

#[derive(Default)]
struct Repo(BTreeMap<String, Vec<u8>>);

impl TreeReader for Repo {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        Ok(self.0.get(path).cloned())
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        Ok(self
            .0
            .keys()
            .filter_map(|file| file.strip_suffix("/.archkeel.json"))
            .filter(|path| {
                path.strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.contains('/'))
            })
            .map(str::to_owned)
            .collect())
    }
}

fn node(id: &str) -> Value {
    json!({"schema": NODE6_SCHEMA, "id": id, "responsibilities": ["Own its directory."]})
}

fn provider(binding: Option<&str>) -> Value {
    let mut operation = json!({"name": "decide"});
    if let Some(binding) = binding {
        operation["binding"] = json!(binding);
    }
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [operation]}]);
    eval
}

fn consumer(through: &[&str]) -> Value {
    let mut core = node("core");
    core["requires"] =
        json!([{"component": "eval", "rationale": "Core asks Eval.", "through": through}]);
    core
}

fn repo(root: Value, children: &[(&str, Value)]) -> Repo {
    let mut repo = Repo::default();
    repo.0
        .insert(NODE_FILE.to_owned(), root.to_string().into_bytes());
    for (dir, value) in children {
        repo.0
            .insert(format!("{dir}/{NODE_FILE}"), value.to_string().into_bytes());
    }
    repo
}

fn refusal(root: Value, children: &[(&str, Value)]) -> String {
    match assemble_directory_tree(&repo(root, children)) {
        Err(error) => error.to_string(),
        Ok(_) => "assembled".to_owned(),
    }
}

#[test]
fn a_valid_v6_tree_gives_core_the_binding_of_the_operation_it_may_call() {
    let tree = assemble_directory_tree(&repo(
        consumer(&["verdicts.decide"]),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    ))
    .unwrap();
    let grants = tree.root().components()[0].requires().as_ref().unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].through()[0].as_text(), "archkeel_eval:decide");
}

#[test]
fn an_empty_through_permits_nothing() {
    let tree = assemble_directory_tree(&repo(
        consumer(&[]),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    ))
    .unwrap();
    assert_eq!(tree.root().components()[0].requires(), &None);
}

#[test]
fn sm3_a_through_that_the_provider_does_not_declare_is_refused() {
    let text = refusal(
        consumer(&["verdicts.ghost"]),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    );
    assert!(text.contains("SM3"), "{text}");
}

#[test]
fn sm2_a_grant_to_an_undeclared_component_is_refused() {
    let text = refusal(consumer(&["verdicts.decide"]), &[]);
    assert!(text.contains("SM2"), "{text}");
}

#[test]
fn sm2_a_second_grant_for_the_same_provider_is_refused() {
    let mut core = consumer(&["verdicts.decide"]);
    core["requires"] = json!([
        {"component": "eval", "rationale": "One.", "through": ["verdicts.decide"]},
        {"component": "eval", "rationale": "Two.", "through": ["verdicts.decide"]}
    ]);
    let text = refusal(core, &[("eval", provider(Some("archkeel_eval:decide")))]);
    assert!(text.contains("SM2"), "{text}");
}

#[test]
fn sm1_a_repeated_interface_name_is_refused() {
    let mut eval = provider(Some("archkeel_eval:decide"));
    let interface = eval["provides"][0].clone();
    eval["provides"] = json!([interface.clone(), interface]);
    let text = refusal(node("core"), &[("eval", eval)]);
    assert!(text.contains("SM1"), "{text}");
}

#[test]
fn m0_limit_an_operation_without_a_binding_cannot_be_granted() {
    let text = refusal(consumer(&["verdicts.decide"]), &[("eval", provider(None))]);
    assert!(text.contains("SM14"), "{text}");
}

#[test]
fn a_marker_5_node_in_a_marker_6_tree_is_refused() {
    let flat = json!({"schema": "archkeel-contract-5", "id": "eval", "responsibilities": ["Own it."], "forbidden_responsibilities": []});
    let text = refusal(node("core"), &[("eval", flat)]);
    assert!(
        text.contains("archkeel-contract-5") || text.contains("schema"),
        "{text}"
    );
}

#[test]
fn x9_an_obligation_is_kept_and_named_as_a_hold_never_dropped_silently() {
    let mut core = consumer(&["verdicts.decide"]);
    core["requires"][0]["obligation"] = json!("required");
    let tree = assemble_directory_tree(&repo(
        core.clone(),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    ))
    .unwrap();
    assert_eq!(tree.documents().as_ref().unwrap()[NODE_FILE], core);
    let holds: Vec<_> = tree
        .holds()
        .iter()
        .map(|hold| (hold.capability, hold.item.as_str()))
        .collect();
    assert_eq!(holds, [("X9 obligation", "requires eval")]);
}

#[test]
fn the_tree_exports_the_documents_as_read_and_names_its_holds() {
    let mut eval = provider(Some("archkeel_eval:decide"));
    eval["provides"][0]["operations"][0]["signature"] =
        json!({"parameters": [{"name": "input", "type": "text"}], "returns": "bool"});
    let tree = assemble_directory_tree(&repo(
        consumer(&["verdicts.decide"]),
        &[("eval", eval.clone())],
    ))
    .unwrap();
    let documents = tree.documents().as_ref().unwrap();
    assert_eq!(documents["eval/.archkeel.json"], eval);
    assert_eq!(tree.holds().len(), 1);
    assert_eq!(tree.holds()[0].capability, "S8 signature conformity");
    assert_eq!(tree.holds()[0].item, "verdicts.decide");
}

#[test]
fn information_loss_control_the_export_reads_back_to_the_same_typed_node_and_a_dropped_field_does_not(
) {
    use crate::node6_parse::parse_node6;
    let mut eval = provider(Some("archkeel_eval:decide"));
    let operation = &mut eval["provides"][0]["operations"][0];
    operation["async"] = json!(true);
    operation["signature"] = json!({"parameters": [{"name": "input", "type": {"optional": "text"}, "omittable": true}],
        "returns": "bool"});
    operation["errors"] = json!(["Failure"]);
    eval["types"] = json!([{"kind": "record", "name": "Failure", "fields": [{"name": "message", "type": "text"}]}]);
    let mut core = consumer(&["verdicts.decide"]);
    core["requires"][0]["obligation"] = json!("required");
    let tree = assemble_directory_tree(&repo(core.clone(), &[("eval", eval.clone())])).unwrap();
    let exported = tree.documents().as_ref().unwrap();
    for (file, source) in [
        (NODE_FILE.to_owned(), core),
        (format!("eval/{NODE_FILE}"), eval),
    ] {
        let root = file == NODE_FILE;
        let kept = parse_node6(exported[&file].to_string().as_bytes(), root).unwrap();
        assert_eq!(
            kept,
            parse_node6(source.to_string().as_bytes(), root).unwrap(),
            "{file}"
        );
        for pointer in [
            "/requires/0/obligation",
            "/provides/0/operations/0/errors",
            "/provides/0/operations/0/signature/returns",
            "/provides/0/operations/0/async",
            "/types",
        ] {
            let mut dropped = source.clone();
            let Some((parent, key)) = pointer.rsplit_once('/') else {
                continue;
            };
            let Some(holder) = dropped.pointer_mut(parent) else {
                continue;
            };
            if holder
                .as_object_mut()
                .and_then(|object| object.remove(key))
                .is_none()
            {
                continue;
            }
            let Ok(loss) = parse_node6(dropped.to_string().as_bytes(), root) else {
                continue;
            };
            assert_ne!(
                loss, kept,
                "{file} {pointer}: dropping the field must change the typed node"
            );
        }
    }
}

/// A hold of this field for this item, by the table of `node6_bridge`.
fn holds_field(tree: &ContractTree, field: &str, item: &str) -> bool {
    tree.holds()
        .iter()
        .any(|hold| hold.field == field && hold.item == item)
}

fn tree_with(eval: Value) -> ContractTree {
    assemble_directory_tree(&repo(node("core"), &[("eval", eval)])).unwrap()
}

#[test]
fn f1_each_dropped_field_alone_is_held() {
    // async only: no signature, no errors.
    let mut only_async = provider(Some("archkeel_eval:decide"));
    only_async["provides"][0]["operations"][0]["async"] = json!(false);
    let tree = tree_with(only_async);
    assert!(holds_field(&tree, "Operation.async", "verdicts.decide"));
    assert_eq!(tree.holds().len(), 1);
    // omittable only: a method parameter inside a type; the method signature is what holds it.
    let mut omittable = provider(None);
    omittable["types"] = json!([{"kind": "record", "name": "Box", "fields": [{"name": "a", "type": "text", "omittable": true}],
        "methods": [{"name": "put", "signature": {"parameters": [{"name": "x", "type": "text", "omittable": true}], "returns": "unit"}}]}]);
    let tree = tree_with(omittable);
    assert!(
        holds_field(&tree, "Operation.signature", "Box.put"),
        "{:?}",
        tree.holds()
    );
    assert!(holds_field(&tree, "DataType.fields", "Box"));
    // a constant type
    let mut constant = provider(None);
    constant["constants"] =
        json!([{"name": "LIMIT", "type": "number", "binding": "pkg.api:LIMIT"}]);
    assert!(holds_field(&tree_with(constant), "Constant.type", "LIMIT"));
    // lifecycle details: a planned operation, type and constant without a binding; a grant lifecycle
    let mut planned = provider(None);
    planned["provides"][0]["operations"][0]["lifecycle"] = json!("planned");
    planned["types"] = json!([{"kind": "opaque", "name": "Later", "lifecycle": "planned"}]);
    planned["constants"] = json!([{"name": "LATER", "type": "number", "lifecycle": "planned"}]);
    let tree = tree_with(planned);
    for (field, item) in [
        ("Operation.lifecycle", "verdicts.decide"),
        ("DataType.lifecycle", "Later"),
        ("Constant.lifecycle", "LATER"),
    ] {
        assert!(
            holds_field(&tree, field, item),
            "{field} {item}: {:?}",
            tree.holds()
        );
    }
    let mut grant = consumer(&["verdicts.decide"]);
    grant["requires"][0]["lifecycle"] = json!("planned");
    let tree = assemble_directory_tree(&repo(
        grant,
        &[("eval", provider(Some("archkeel_eval:decide")))],
    ))
    .unwrap();
    assert!(holds_field(&tree, "Grant.lifecycle", "requires eval"));
}

#[test]
fn f2_the_export_is_the_typed_document_and_the_serializer_is_stable() {
    use crate::node6_parse::parse_node6;
    let mut eval = provider(Some("archkeel_eval:decide"));
    eval["provides"][0]["operations"][0]["signature"] =
        json!({"parameters": [], "returns": "unit"});
    let tree = tree_with(eval);
    let exported = &tree.documents().as_ref().unwrap()[&format!("eval/{NODE_FILE}")];
    let typed = parse_node6(exported.to_string().as_bytes(), false).unwrap();
    assert_eq!(serde_json::to_value(&typed).unwrap(), *exported);
}

#[test]
fn f5_the_binding_refusal_covers_only_the_m0_limit() {
    // SM14 here is the M0 limit (no derivation yet, S7). A grant on a bound operation is read: see the valid case.
    let text = refusal(consumer(&["verdicts.decide"]), &[("eval", provider(None))]);
    assert!(text.contains("SM14") && text.contains("S7"), "{text}");
}

#[test]
fn sm20_two_nodes_in_one_directory_are_refused() {
    use crate::node6_parse::parse_node6;
    use crate::node6_semantic::{check, Entry};
    let first = parse_node6(node("core").to_string().as_bytes(), false).unwrap();
    let second = parse_node6(node("eval").to_string().as_bytes(), false).unwrap();
    let entries = [
        Entry {
            file: "src/.archkeel.json",
            node: &first,
        },
        Entry {
            file: "src/.archkeel.json",
            node: &second,
        },
    ];
    let finding = check(&entries).expect_err("a directory holds one component");
    assert!(finding.message.starts_with("SM20"), "{}", finding.message);
    let apart = [
        Entry {
            file: "a/.archkeel.json",
            node: &first,
        },
        Entry {
            file: "b/.archkeel.json",
            node: &second,
        },
    ];
    assert!(check(&apart).is_ok());
}

#[test]
fn a_type_only_grant_stays_in_the_document_even_when_the_projection_drops_it() {
    // The provider declares no bound item, so the Eval projection has nothing to select and drops the grant.
    // The v6 document is the authority: it keeps the grant, `through: []` and all.
    let core = {
        let mut core = node("core");
        core["requires"] =
            json!([{"component": "eval", "rationale": "Name its types.", "through": []}]);
        core
    };
    let eval = node("eval");
    let tree = assemble_directory_tree(&repo(core.clone(), &[("eval", eval)])).unwrap();
    assert_eq!(
        tree.root().components()[0].requires(),
        &None,
        "the projection permits nothing"
    );
    assert_eq!(
        tree.documents().as_ref().unwrap()[NODE_FILE],
        core,
        "the document keeps the grant"
    );
    let kept = tree.documents().as_ref().unwrap()[NODE_FILE]["requires"][0]["through"].clone();
    assert_eq!(kept, json!([]));
}

/// A test fixture holds its own root contract: below the root it is a node with `rules`, which a child may not hold.
fn fixture_root() -> Value {
    let mut fixture = node("fixture");
    fixture["rules"] = json!([]);
    fixture
}

fn with_exclude(paths: Value) -> Value {
    let mut root = node("system");
    root["scan"] = json!({"exclude": paths});
    root
}

#[test]
fn an_excluded_directory_with_a_nested_root_contract_is_skipped_by_the_node_walk() {
    let tree = assemble_directory_tree(&repo(
        with_exclude(json!(["fixtures"])),
        &[("fixtures", fixture_root()), ("shell", node("shell"))],
    ))
    .expect("the fixture is outside the walk");
    let files: Vec<String> = tree
        .documents
        .as_ref()
        .expect("documents")
        .keys()
        .cloned()
        .collect();
    assert!(
        files.iter().all(|file| !file.starts_with("fixtures")),
        "{files:?}"
    );
    assert!(
        files.iter().any(|file| file == "shell/.archkeel.json"),
        "{files:?}"
    );
}

#[test]
fn the_same_directory_that_is_not_excluded_is_refused_by_name() {
    let text = refusal(node("system"), &[("fixtures", fixture_root())]);
    assert!(text.contains("fixtures/.archkeel.json"), "{text}");
    let other = refusal(
        with_exclude(json!(["generated"])),
        &[("fixtures", fixture_root())],
    );
    assert!(other.contains("fixtures/.archkeel.json"), "{other}");
}

#[test]
fn an_excluded_directory_below_a_node_is_skipped_and_its_sibling_is_not() {
    let tree = assemble_directory_tree(&repo(
        with_exclude(json!(["native/fixtures"])),
        &[
            ("native", node("native")),
            ("native/fixtures", fixture_root()),
            ("native/eval", node("eval")),
        ],
    ))
    .expect("only native/fixtures is skipped");
    let files: Vec<String> = tree
        .documents
        .as_ref()
        .expect("documents")
        .keys()
        .cloned()
        .collect();
    assert!(
        files
            .iter()
            .any(|file| file == "native/eval/.archkeel.json"),
        "{files:?}"
    );
    assert!(
        files.iter().all(|file| !file.contains("fixtures")),
        "{files:?}"
    );
}

#[test]
fn an_excluded_path_that_does_not_exist_is_no_error() {
    assert_eq!(
        refusal(with_exclude(json!(["node_modules", "native/target"])), &[]),
        "assembled"
    );
}

#[test]
fn an_excluded_path_that_is_absolute_or_leaves_the_repository_is_refused_by_name() {
    for bad in ["/etc", "../outside", "a/../b", "a:b", "a//b", "a/"] {
        let text = refusal(with_exclude(json!([bad])), &[]);
        assert!(
            text.contains("SafePath") && text.contains(bad),
            "{bad}: {text}"
        );
    }
    let empty = refusal(with_exclude(json!([])), &[]);
    assert!(empty.contains("at least 1 item"), "{empty}");
}

#[test]
fn a_scan_that_states_only_part_of_its_measuring_area_is_refused() {
    let mut root = node("system");
    root["scan"] = json!({"language": "rust", "exclude": ["fixtures"]});
    let text = refusal(root, &[]);
    assert!(
        text.contains("language") && text.contains("together"),
        "{text}"
    );
}

#[test]
fn the_tree_states_what_the_node_walk_skipped() {
    let tree = assemble_directory_tree(&repo(
        with_exclude(json!(["fixtures", "node_modules", "native/target"])),
        &[("fixtures", fixture_root()), ("shell", node("shell"))],
    ))
    .expect("a foreign root contract is no boundary of this tree");
    // Sorted; a path that does not exist stays in the list. One node file of an excluded directory was skipped.
    assert_eq!(tree.excluded, ["fixtures", "native/target", "node_modules"]);
    assert_eq!(tree.skipped_node_files, 1);
}

#[test]
fn an_exclude_never_hides_a_component_of_this_tree() {
    let text = refusal(
        with_exclude(json!(["shell"])),
        &[("shell", node("shell")), ("fixtures", fixture_root())],
    );
    assert_eq!(text, "exclude hides component shell at shell", "{text}");
}

#[test]
fn a_grant_to_a_component_declared_only_in_an_excluded_directory_is_refused() {
    let mut foreign = fixture_root();
    foreign["id"] = json!("ghost");
    let mut root = with_exclude(json!(["fixtures"]));
    root["requires"] =
        json!([{"component": "ghost", "rationale": "Use the fixture.", "through": []}]);
    let text = refusal(root, &[("fixtures", foreign)]);
    assert!(
        text.contains("SM2") && text.contains("ghost") && text.contains("no node declares"),
        "{text}"
    );
}
