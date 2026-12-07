// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::cell::RefCell;

use super::*;
use crate::NO_CONTRACT_REVISION;

/// What another writer does to the repository.
type Another = Box<dyn FnOnce(&Memory)>;

/// A repository in memory. `refuse` names a path that the store treats as an escape.
struct Memory {
    files: RefCell<BTreeMap<String, Vec<u8>>>,
    refuse: Option<&'static str>,
    /// What another writer does at the moment this one gets the lock.
    at_lock: RefCell<Option<Another>>,
}

impl TreeReader for Memory {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        // Like the repository reader: a file in a directory that does not exist cannot be read.
        let files = self.files.borrow();
        if let Some((parent, _)) = path.rsplit_once('/') {
            let below = format!("{parent}/");
            if !files.keys().any(|file| file.starts_with(&below)) {
                return Err(ReadFailure::Unreadable);
            }
        }
        Ok(files.get(path).cloned())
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

fn node(id: &str) -> Vec<u8> {
    json!({"schema": NODE6_SCHEMA, "id": id, "responsibilities": ["Own its directory."]})
        .to_string()
        .into_bytes()
}

fn repository(refuse: Option<&'static str>) -> Memory {
    let mut files = BTreeMap::new();
    files.insert(NODE_FILE.to_owned(), node("app"));
    let mut eval = json!({"schema": NODE6_SCHEMA, "id": "eval", "responsibilities": ["Decide."]});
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

fn apply(store: &Memory, edit: Value) -> Result<Receipt, WriteError> {
    let expected = read_revision(store).expect("the tree assembles");
    edit_contract(store, &expected, edit.to_string().as_bytes())
}

fn snapshot(store: &Memory) -> BTreeMap<String, Vec<u8>> {
    store.files.borrow().clone()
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
        json!({"op": "add_grant", "component": "core", "grant": {"component": "eval", "rationale": "Ask.", "through": ["verdicts.decide"]}}),
        json!({"op": "remove_responsibility", "component": "eval", "text": "Decide."}),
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
fn a_marker_5_or_flat_repository_is_refused_not_edited() {
    // The writer edits marker-6 documents only: nothing is added for marker 5 or the flat file.
    let marker_5 = Memory {
        files: RefCell::new(BTreeMap::from([(
            NODE_FILE.to_owned(),
            json!({"schema": crate::NODE_SCHEMA, "id": "app", "responsibilities": [], "forbidden_responsibilities": []})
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

fn empty() -> Memory {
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

/// Counts the reads, and refuses every read after `limit`: the shared read budget of one writer.
struct Budget<'a> {
    inner: &'a Memory,
    reads: std::cell::Cell<usize>,
    limit: usize,
    at_write: std::cell::Cell<usize>,
}

impl TreeReader for Budget<'_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > self.limit {
            return Err(ReadFailure::Unreadable);
        }
        self.inner.read(path)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > self.limit {
            return Err(ReadFailure::Unreadable);
        }
        self.inner.child_dirs(dir)
    }
}

impl ContractStore for Budget<'_> {
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
        self.at_write.set(self.reads.get());
        self.inner.write(path, bytes)
    }

    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
        Ok(work())
    }
}

/// Codex #2499 P2: the reads after a commit must not decide whether a written edit looks failed.
#[test]
fn an_edit_that_used_all_the_read_budget_before_the_write_is_still_applied() {
    let edit =
        json!({"op": "add_responsibility", "component": "eval", "text": "Hold it."}).to_string();
    let measuring = repository(None);
    let counted = Budget {
        inner: &measuring,
        reads: 0.into(),
        limit: usize::MAX,
        at_write: 0.into(),
    };
    let revision = read_revision(&measuring).unwrap();
    edit_contract(&counted, &revision, edit.as_bytes()).unwrap();
    let before_write = counted.at_write.get();
    assert!(before_write > 0 && counted.reads.get() >= before_write);
    let store = repository(None);
    let tight = Budget {
        inner: &store,
        reads: 0.into(),
        limit: before_write,
        at_write: 0.into(),
    };
    let done = edit_contract(&tight, &revision, edit.as_bytes());
    assert!(done.is_ok(), "the write happened: {done:?}");
    assert_eq!(done.unwrap().revision, read_revision(&store).unwrap());
}

/// Another writer replaces a node file when the layout file is read.
struct ChangesAtLayout<'a>(&'a Memory);

impl TreeReader for ChangesAtLayout<'_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        if path == LAYOUT_FILE {
            self.0
                .files
                .borrow_mut()
                .insert(NODE_FILE.to_owned(), node("app-changed"));
        }
        self.0.read(path)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.0.child_dirs(dir)
    }
}

/// Codex #2499 P2: the revision of an answer is the revision of the tree that the answer shows.
#[test]
fn the_revision_of_an_answer_describes_the_tree_that_it_returns() {
    let store = repository(None);
    let tree = assemble_directory_tree(&store).unwrap();
    let revision = tree_revision(&tree, &ChangesAtLayout(&store)).unwrap();
    let digest = tree
        .revision()
        .as_ref()
        .unwrap()
        .digest()
        .as_text()
        .to_owned();
    assert!(revision.starts_with(&format!("{digest}:")), "{revision}");
    assert_ne!(
        read_revision(&store).unwrap(),
        revision,
        "the store moved on; the answer did not"
    );
}
