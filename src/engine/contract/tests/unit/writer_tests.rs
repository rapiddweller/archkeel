// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::cell::RefCell;

use super::*;
use crate::policy::ReadFailure;
use crate::writer::NO_CONTRACT_REVISION;

/// What another writer does to the repository.
pub(super) type Another = Box<dyn FnOnce(&Memory)>;

/// A repository in memory. `refuse` names a path that the store treats as an escape.
pub(super) struct Memory {
    pub(super) files: RefCell<BTreeMap<String, Vec<u8>>>,
    pub(super) refuse: Option<&'static str>,
    /// What another writer does at the moment this one gets the lock.
    pub(super) at_lock: RefCell<Option<Another>>,
}

impl TreeReader for Memory {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        // Match TreeReader: absent parent directories return None; unreadable ones return Err.
        Ok(self.files.borrow().get(path).cloned())
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let children: std::collections::BTreeSet<String> = self
            .files
            .borrow()
            .keys()
            .filter_map(|file| file.strip_prefix(&prefix))
            .filter_map(|rest| {
                rest.split_once('/')
                    .map(|(child, _)| format!("{prefix}{child}"))
            })
            .collect();
        Ok(children.into_iter().collect())
    }
}

impl ContractStore for Memory {
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
        if self.refuse == Some(path) {
            return Err(WriteFailure::Escape);
        }
        self.files
            .borrow_mut()
            .insert(path.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
        let other = self.at_lock.borrow_mut().take();
        if let Some(other) = other {
            other(self);
        }
        Ok(work())
    }
}

pub(super) fn node(id: &str) -> Vec<u8> {
    json!({"schema": NODE_SCHEMA, "id": id, "responsibilities": ["Own its directory."]})
        .to_string()
        .into_bytes()
}

pub(super) fn repository(refuse: Option<&'static str>) -> Memory {
    let mut files = BTreeMap::new();
    files.insert(NODE_FILE.to_owned(), node("app"));
    let mut eval = json!({"schema": NODE_SCHEMA, "id": "eval", "responsibilities": ["Decide."]});
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide"}]}]);
    files.insert(
        format!("native/eval/{NODE_FILE}"),
        eval.to_string().into_bytes(),
    );
    Memory {
        files: RefCell::new(files),
        refuse,
        at_lock: RefCell::new(None),
    }
}

pub(super) fn apply(store: &Memory, edit: Value) -> Result<Receipt, WriteError> {
    let expected = read_revision(store).expect("the tree assembles");
    edit_contract(store, &expected, edit.to_string().as_bytes())
}

pub(super) fn snapshot(store: &Memory) -> BTreeMap<String, Vec<u8>> {
    store.files.borrow().clone()
}

#[test]
fn an_edit_cannot_write_into_a_tree_with_misplaced_ownership() {
    let store = repository(None);
    let revision = read_revision(&store).unwrap();
    let mut child = crate::testing::node("eval");
    child["owns"] = json!(["native/model/lib.rs"]);
    store
        .write("native/eval/.archkeel.json", child.to_string().as_bytes())
        .unwrap();
    let before = snapshot(&store);

    let error = edit_contract(
        &store,
        &revision,
        br#"{"op":"add_responsibility","component":"app","text":"Own the entry point."}"#,
    )
    .expect_err("the invalid tree must not be written");
    assert!(matches!(error, WriteError::Invalid(message) if message.contains("SM22")));
    assert_eq!(snapshot(&store), before);
}

#[test]
fn a_typed_edit_changes_one_file_and_moves_the_revision() {
    let store = repository(None);
    let before = read_revision(&store).unwrap();
    let receipt = apply(
        &store,
        json!({"op": "add_responsibility", "component": "eval", "text": "Fold the results."}),
    )
    .unwrap();
    assert_eq!(receipt.files, [format!("native/eval/{NODE_FILE}")]);
    assert_ne!(receipt.revision, before);
    assert_eq!(receipt.revision, read_revision(&store).unwrap());
    let written =
        String::from_utf8(snapshot(&store)[&format!("native/eval/{NODE_FILE}")].clone()).unwrap();
    assert!(written.contains("Fold the results."), "{written}");
}

#[test]
fn every_operation_has_a_valid_case() {
    let store = repository(None);
    let edits = [
        json!({"op": "add_component", "directory": "native/core", "id": "core", "responsibilities": ["Start the process."]}),
        json!({"op": "add_interface", "component": "eval", "id": "reports", "operation": {"name": "report"}}),
        json!({"op": "add_operation", "component": "eval", "interface": "reports", "operation": {"name": "explain"}}),
        json!({"op": "add_type", "component": "eval", "data_type": {"kind": "opaque", "name": "Outcome"}}),
        json!({"op": "set_type", "component": "eval", "data_type": {"kind": "record", "name": "Outcome", "fields": [{"name": "ok", "type": "bool"}]}}),
        json!({"op": "add_grant", "component": "core", "grant": {"component": "eval", "rationale": "Ask.", "through": ["verdicts.decide"]}}),
        json!({"op": "add_rule", "rule": {"id": "NO-CYCLES", "kind": "no_component_cycles", "rationale": "Stay acyclic.", "decided_by": "agent", "provenance": ["AD-1"]}}),
        json!({"op": "set_rule", "rule": {"id": "NO-CYCLES", "kind": "no_component_cycles", "rationale": "Keep components acyclic.", "decided_by": "agent", "provenance": ["AD-1"]}}),
        json!({"op": "remove_rule", "id": "NO-CYCLES"}),
        json!({"op": "remove_responsibility", "component": "eval", "text": "Decide."}),
        json!({"op": "add_forbidden_responsibility", "component": "eval", "text": "Read files."}),
        json!({"op": "remove_forbidden_responsibility", "component": "eval", "text": "Read files."}),
        json!({"op": "set_layer", "component": "eval", "layer": "domain"}),
        json!({"op": "set_layer", "component": "eval", "layer": null}),
        json!({"op": "set_lifecycle", "component": "core", "lifecycle": "planned"}),
        json!({"op": "set_lifecycle", "component": "core", "lifecycle": null}),
        json!({"op": "set_grant", "component": "core", "grant": {"component": "eval", "rationale": "Ask again.", "through": ["verdicts.decide"]}}),
        json!({"op": "set_operation", "component": "eval", "interface": "reports", "operation": {"name": "explain", "signature": {"parameters": [{"name": "who", "type": "Outcome"}], "returns": "Outcome"}, "errors": ["Outcome"]}}),
        json!({"op": "remove_operation", "component": "eval", "interface": "reports", "name": "explain"}),
        json!({"op": "remove_type", "component": "eval", "name": "Outcome"}),
        json!({"op": "remove_grant", "component": "core", "provider": "eval"}),
        json!({"op": "remove_interface", "component": "eval", "id": "reports"}),
        json!({"op": "set_layout", "positions": [{"id": "core", "x": 1.0, "y": 2.0}, {"id": "eval", "x": 3.0, "y": 4.0}]}),
    ];
    for edit in edits {
        let name = edit["op"].as_str().unwrap().to_owned();
        let result = apply(&store, edit);
        assert!(result.is_ok(), "{name}: {result:?}");
    }
    assert!(snapshot(&store).contains_key(LAYOUT_FILE));
    assert!(snapshot(&store).contains_key(&format!("native/core/{NODE_FILE}")));
}

#[test]
fn a_stale_revision_is_refused_and_the_files_stay() {
    let store = repository(None);
    let old = read_revision(&store).unwrap();
    apply(
        &store,
        json!({"op": "add_responsibility", "component": "eval", "text": "First."}),
    )
    .unwrap();
    let before = snapshot(&store);
    let edit =
        json!({"op": "add_responsibility", "component": "eval", "text": "Second."}).to_string();
    let error = edit_contract(&store, &old, edit.as_bytes()).unwrap_err();
    assert!(matches!(error, WriteError::Stale { .. }), "{error:?}");
    assert_eq!(snapshot(&store), before);
}

#[test]
fn an_invalid_edit_writes_nothing() {
    let store = repository(None);
    let before = snapshot(&store);
    let invalid = [
        // The typed reader refuses the name.
        json!({"op": "add_operation", "component": "eval", "interface": "verdicts", "operation": {"name": "not a name"}}),
        // The tree refuses the grant: no such operation (SM3).
        json!({"op": "add_grant", "component": "app", "grant": {"component": "eval", "rationale": "Ask.", "through": ["verdicts.ghost"]}}),
        // The tree refuses a repeated interface (SM1).
        json!({"op": "add_interface", "component": "eval", "id": "verdicts", "operation": {"name": "other"}}),
        // The layout names no component (SM9).
        json!({"op": "set_layout", "positions": [{"id": "ghost", "x": 0.0, "y": 0.0}]}),
        // The component does not exist.
        json!({"op": "add_responsibility", "component": "ghost", "text": "x"}),
        // A removal that names nothing, and a layer that is only blanks.
        json!({"op": "remove_grant", "component": "app", "provider": "eval"}),
        json!({"op": "remove_forbidden_responsibility", "component": "eval", "text": "Nothing."}),
        json!({"op": "remove_operation", "component": "eval", "interface": "verdicts", "name": "ghost"}),
        json!({"op": "set_layer", "component": "eval", "layer": "  "}),
        json!({"op": "set_operation", "component": "eval", "interface": "verdicts", "operation": {"name": "ghost"}}),
        // Removing the last operation would leave this interface empty.
        json!({"op": "remove_operation", "component": "eval", "interface": "verdicts", "name": "decide"}),
        json!({"op": "set_lifecycle", "component": "eval", "lifecycle": "retired"}),
        // An unknown operation of the writer.
        json!({"op": "delete_everything"}),
    ];
    for edit in invalid {
        let error = apply(&store, edit.clone()).unwrap_err();
        assert!(matches!(error, WriteError::Invalid(_)), "{edit}: {error:?}");
        assert_eq!(snapshot(&store), before, "{edit}");
    }
}

#[test]
fn an_unsafe_path_is_refused_by_the_writer_and_by_the_store() {
    let store = repository(None);
    let before = snapshot(&store);
    for directory in ["../outside", "/etc", "native/../x", ".hidden", "a b", ""] {
        let error = apply(&store, json!({"op": "add_component", "directory": directory, "id": "x", "responsibilities": []})).unwrap_err();
        assert!(
            matches!(error, WriteError::Unsafe(_)),
            "{directory:?}: {error:?}"
        );
    }
    assert_eq!(snapshot(&store), before);
    let blocked = repository(Some("native/core/.archkeel.json"));
    let before = snapshot(&blocked);
    let error = apply(&blocked, json!({"op": "add_component", "directory": "native/core", "id": "core", "responsibilities": []})).unwrap_err();
    assert!(matches!(error, WriteError::Unsafe(_)), "{error:?}");
    assert_eq!(snapshot(&blocked), before);
}

#[test]
fn add_component_never_overwrites_a_node_hidden_from_child_dirs() {
    struct HiddenChild(Memory);
    impl TreeReader for HiddenChild {
        fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
            self.0.read(path)
        }
        fn child_dirs(&self, _dir: &str) -> Result<Vec<String>, ReadFailure> {
            Ok(Vec::new())
        }
    }
    impl ContractStore for HiddenChild {
        fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
            self.0.write(path, bytes)
        }
        fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
            self.0.exclusive(work)
        }
    }

    let inner = repository(None);
    let hidden = "ignored/.archkeel.json";
    let original = json!({
        "schema": "archkeel-contract-6",
        "id": "existing",
        "responsibilities": ["Keep me intact."]
    })
    .to_string()
    .into_bytes();
    inner
        .files
        .borrow_mut()
        .insert(hidden.to_owned(), original.clone());
    let store = HiddenChild(inner);
    let expected = read_revision(&store).unwrap();
    let edit = json!({
        "op": "add_component",
        "directory": "ignored",
        "id": "replacement",
        "responsibilities": ["Must fail."]
    });
    let error = edit_contract(&store, &expected, edit.to_string().as_bytes()).unwrap_err();
    assert!(matches!(error, WriteError::Exists(_)), "{error:?}");
    assert_eq!(
        store.0.files.borrow().get(hidden).map(Vec::as_slice),
        Some(original.as_slice())
    );
}

#[test]
fn a_marker_5_or_flat_repository_is_refused_not_edited() {
    // The writer edits marker-6 documents only: nothing is added for marker 5 or the flat file.
    let marker_5 = Memory {
        files: RefCell::new(BTreeMap::from([(
            NODE_FILE.to_owned(),
            json!({"schema": "archkeel-contract-5", "id": "app", "responsibilities": [], "forbidden_responsibilities": []})
                .to_string()
                .into_bytes(),
        )])),
        refuse: None,
        at_lock: RefCell::new(None),
    };
    let flat = Memory {
        files: RefCell::new(BTreeMap::from([(
            "architecture-contract.json".to_owned(),
            b"{}".to_vec(),
        )])),
        refuse: None,
        at_lock: RefCell::new(None),
    };
    for store in [&marker_5, &flat] {
        let before = snapshot(store);
        let edit = json!({"op": "add_responsibility", "component": "app", "text": "x"}).to_string();
        let error = edit_contract(store, "any", edit.as_bytes()).unwrap_err();
        assert!(matches!(error, WriteError::Invalid(_)), "{error:?}");
        assert_eq!(snapshot(store), before);
    }
}

#[test]
fn the_tree_is_read_and_checked_under_the_lock_not_before_it() {
    // Another writer finishes just before this one holds the lock. This one read revision R earlier; under
    // the lock the revision is R', so the edit is stale and nothing is written, even though it was valid at R.
    let store = repository(None);
    let expected = read_revision(&store).unwrap();
    *store.at_lock.borrow_mut() = Some(Box::new(|other: &Memory| {
        let mut files = other.files.borrow_mut();
        let file = format!("native/eval/{NODE_FILE}");
        let mut document: Value = serde_json::from_slice(&files[&file]).unwrap();
        document["responsibilities"] = json!(["Changed by another writer."]);
        files.insert(file, document.to_string().into_bytes());
    }));
    let before_edit = snapshot(&store);
    let edit =
        json!({"op": "add_responsibility", "component": "eval", "text": "Mine."}).to_string();
    let error = edit_contract(&store, &expected, edit.as_bytes()).unwrap_err();
    assert!(matches!(error, WriteError::Stale { .. }), "{error:?}");
    assert!(
        !String::from_utf8_lossy(&snapshot(&store)[&format!("native/eval/{NODE_FILE}")])
            .contains("Mine.")
    );
    assert_ne!(
        snapshot(&store),
        before_edit,
        "only the other writer changed the files"
    );
}

/// A store whose write lands, and then reports that the file is not at its path from the root.
struct Misplacing(Memory);

impl TreeReader for Misplacing {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        self.0.read(path)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.0.child_dirs(dir)
    }
}

impl ContractStore for Misplacing {
    fn write(&self, _path: &str, _bytes: &[u8]) -> Result<(), WriteFailure> {
        Err(WriteFailure::Misplaced)
    }

    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
        self.0.exclusive(work)
    }
}

#[test]
fn a_file_that_went_elsewhere_is_never_reported_as_a_success() {
    let store = Misplacing(repository(None));
    let expected = read_revision(&store).unwrap();
    let edit = json!({"op": "add_responsibility", "component": "eval", "text": "x"}).to_string();
    let error = edit_contract(&store, &expected, edit.as_bytes()).unwrap_err();
    assert!(
        matches!(&error, WriteError::UnsafeAfterWrite { message, .. } if message.contains("was renamed")),
        "{error:?}"
    );
}

/// A store that cannot be read once a file has been written.
struct BlindAfterWrite(Memory, std::cell::Cell<bool>);

impl TreeReader for BlindAfterWrite {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        if self.1.get() {
            return Err(ReadFailure::Unreadable);
        }
        self.0.read(path)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.0.child_dirs(dir)
    }
}

impl ContractStore for BlindAfterWrite {
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
        self.0.write(path, bytes)?;
        self.1.set(true);
        Ok(())
    }

    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
        self.0.exclusive(work)
    }
}

#[test]
fn a_store_that_cannot_be_read_after_the_write_does_not_make_a_written_edit_look_failed() {
    let store = BlindAfterWrite(repository(None), std::cell::Cell::new(false));
    let expected = read_revision(&store).unwrap();
    let edit = json!({"op": "add_responsibility", "component": "eval", "text": "x"}).to_string();
    let receipt = edit_contract(&store, &expected, edit.as_bytes()).unwrap();
    assert_eq!(receipt.files, [format!("native/eval/{NODE_FILE}")]);
    assert!(
        read_revision(&store).is_err(),
        "the store is blind after the write"
    );
    assert!(
        String::from_utf8_lossy(&store.0.files.borrow()[&format!("native/eval/{NODE_FILE}")])
            .contains('x')
    );
}

pub(super) fn empty() -> Memory {
    Memory {
        files: RefCell::new(BTreeMap::new()),
        refuse: None,
        at_lock: RefCell::new(None),
    }
}

#[test]
fn init_contract_creates_the_root_document_and_nothing_else() {
    let store = empty();
    let edit = json!({"op": "init_contract", "id": "app", "responsibilities": ["Own the system."]});
    let receipt = edit_contract(&store, NO_CONTRACT_REVISION, edit.to_string().as_bytes()).unwrap();
    assert_eq!(receipt.files, [NODE_FILE.to_owned()]);
    assert_eq!(
        snapshot(&store).keys().collect::<Vec<_>>(),
        [NODE_FILE],
        "no scan configuration"
    );
    assert_eq!(receipt.revision, read_revision(&store).unwrap());
    // The new Contract takes ordinary edits.
    let more = apply(
        &store,
        json!({"op": "add_component", "directory": "core", "id": "core", "responsibilities": []}),
    );
    assert!(more.is_ok(), "{more:?}");
}

#[test]
fn init_contract_never_overwrites_a_contract_and_never_writes_an_invalid_one() {
    let existing = repository(None);
    let before = snapshot(&existing);
    let init = json!({"op": "init_contract", "id": "other", "responsibilities": []}).to_string();
    let error = edit_contract(&existing, NO_CONTRACT_REVISION, init.as_bytes()).unwrap_err();
    assert!(matches!(error, WriteError::Exists(_)), "{error:?}");
    assert_eq!(snapshot(&existing), before);
    // A root document of an older generation is a contract that exists too.
    let old = empty();
    old.files
        .borrow_mut()
        .insert(NODE_FILE.to_owned(), b"{}".to_vec());
    let error = edit_contract(&old, NO_CONTRACT_REVISION, init.as_bytes()).unwrap_err();
    assert!(matches!(error, WriteError::Exists(_)), "{error:?}");
    assert_eq!(old.files.borrow().len(), 1);
    let store = empty();
    let bad =
        json!({"op": "init_contract", "id": "Not A Slug", "responsibilities": []}).to_string();
    assert!(matches!(
        edit_contract(&store, NO_CONTRACT_REVISION, bad.as_bytes()),
        Err(WriteError::Invalid(_))
    ));
    let wrong = edit_contract(&store, "abc", init.as_bytes());
    assert!(matches!(wrong, Err(WriteError::Invalid(_))), "{wrong:?}");
    assert!(snapshot(&store).is_empty());
}

#[test]
fn set_type_and_rule_edits_preserve_decided_by_and_refuse_invalid_inputs() {
    let store = repository(None);
    apply(
        &store,
        json!({"op": "add_type", "component": "eval", "data_type": {"kind": "opaque", "name": "Outcome"}}),
    )
    .unwrap();
    let updated =
        json!({"kind": "record", "name": "Outcome", "fields": [{"name": "ok", "type": "bool"}]});
    apply(
        &store,
        json!({"op": "set_type", "component": "eval", "data_type": updated}),
    )
    .unwrap();
    let eval_doc: Value =
        serde_json::from_slice(&snapshot(&store)[&format!("native/eval/{NODE_FILE}")]).unwrap();
    assert_eq!(eval_doc["types"][0]["kind"], "record");

    let rule = json!({"id": "NO-CYCLES", "kind": "no_component_cycles", "rationale": "Stay acyclic.", "decided_by": "agent", "provenance": ["AD-1"]});
    let receipt = apply(&store, json!({"op": "add_rule", "rule": rule})).unwrap();
    assert_eq!(receipt.files, [NODE_FILE.to_owned()]);
    let root_doc: Value = serde_json::from_slice(&snapshot(&store)[NODE_FILE]).unwrap();
    assert_eq!(root_doc["rules"][0]["decided_by"], "agent");

    let before = snapshot(&store);
    let refused = [
        json!({"op": "set_type", "component": "eval", "data_type": {"kind": "opaque", "name": "Ghost"}}),
        json!({"op": "set_type", "component": "eval", "data_type": {"kind": "bogus", "name": "Outcome"}}),
        json!({"op": "set_type", "component": "eval", "data_type": {"kind": "opaque"}}),
        json!({"op": "add_rule", "rule": {"id": "NO-CYCLES", "kind": "no_component_cycles", "rationale": "Dup.", "decided_by": "agent", "provenance": ["AD-1"]}}),
        json!({"op": "add_rule", "rule": {"id": "NO-PROV", "kind": "no_component_cycles", "rationale": "Missing provenance.", "decided_by": "agent"}}),
        json!({"op": "add_rule", "rule": {"id": "BAD", "kind": "not_a_rule", "rationale": "Bad.", "provenance": ["AD-1"]}}),
        json!({"op": "add_rule", "rule": {"kind": "no_component_cycles", "rationale": "No id.", "provenance": ["AD-1"]}}),
        json!({"op": "set_rule", "rule": {"id": "GHOST", "kind": "no_component_cycles", "rationale": "Missing.", "decided_by": "agent", "provenance": ["AD-1"]}}),
        json!({"op": "set_rule", "rule": {"id": "NO-CYCLES", "kind": "not_a_rule", "rationale": "Bad.", "provenance": ["AD-1"]}}),
        json!({"op": "remove_rule", "id": "GHOST"}),
    ];
    for edit in refused {
        let error = apply(&store, edit.clone()).unwrap_err();
        assert!(matches!(error, WriteError::Invalid(_)), "{edit}: {error:?}");
        assert_eq!(snapshot(&store), before, "{edit}");
    }

    let replaced = json!({"id": "NO-CYCLES", "kind": "no_component_cycles", "rationale": "Updated.", "decided_by": "agent", "provenance": ["AD-1"]});
    apply(&store, json!({"op": "set_rule", "rule": replaced})).unwrap();
    let root_doc: Value = serde_json::from_slice(&snapshot(&store)[NODE_FILE]).unwrap();
    assert_eq!(root_doc["rules"][0]["rationale"], "Updated.");
    assert_eq!(root_doc["rules"][0]["decided_by"], "agent");

    apply(&store, json!({"op": "remove_rule", "id": "NO-CYCLES"})).unwrap();
    let root_doc: Value = serde_json::from_slice(&snapshot(&store)[NODE_FILE]).unwrap();
    assert!(root_doc.get("rules").is_none());
}

#[test]
fn alias_and_external_type_edits_preserve_distinct_identities() {
    let store = repository(None);
    let alias = json!({"kind":"alias","name":"Rows","binding":"app.io:Rows"});
    let external = json!({"kind":"external","name":"PythonRandom","reference":"random:Random"});
    for data in [&alias, &external] {
        let add = json!({"op":"add_type","component":"eval","data_type":data});
        apply(&store, add).unwrap();
    }
    let before = snapshot(&store);
    let doc: Value = serde_json::from_slice(&before[&format!("native/eval/{NODE_FILE}")]).unwrap();
    assert_eq!(doc["types"], json!([alias, external]));
    let invalid = json!({"kind":"external","name":"PythonRandom","binding":"random:Random"});
    assert!(apply(
        &store,
        json!({"op":"set_type","component":"eval","data_type":invalid})
    )
    .is_err());
    assert_eq!(snapshot(&store), before);
}

#[test]
fn add_component_refuses_when_target_node_is_unreadable() {
    struct UnreadableTarget {
        inner: Memory,
        wrote: std::cell::Cell<bool>,
    }

    impl TreeReader for UnreadableTarget {
        fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
            if path == "native/hidden/.archkeel.json" {
                return Err(ReadFailure::Unreadable);
            }
            self.inner.read(path)
        }

        fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
            self.inner.child_dirs(dir)
        }
    }

    impl ContractStore for UnreadableTarget {
        fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
            self.wrote.set(true);
            self.inner.write(path, bytes)
        }

        fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
            self.inner.exclusive(work)
        }
    }

    let store = UnreadableTarget {
        inner: repository(None),
        wrote: std::cell::Cell::new(false),
    };
    let expected = read_revision(&store).expect("the tree assembles");
    let edit = json!({
        "op": "add_component",
        "directory": "native/hidden",
        "id": "hidden",
        "responsibilities": ["Must not overwrite unreadable node."],
    });
    let error = edit_contract(&store, &expected, edit.to_string().as_bytes()).unwrap_err();
    assert!(matches!(error, WriteError::Store(_)), "{error:?}");
    assert!(!store.wrote.get(), "write must not run when read failed");
}
