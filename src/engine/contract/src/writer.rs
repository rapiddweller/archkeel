// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one Contract Writer (AD-3405, slice S4).
//!
//! **This writer writes DRAFT INTENT into the working tree. It authorizes nothing.** A grant, an
//! interface or a type that it writes is a proposal. The authorization of a revision is the protected
//! review in Git (O1, O2), which is a separate decision; a caller, an agent included, that calls this
//! writer authorizes nothing, and `add_grant` writes intent only.
//! Studio, the command line and MCP edit a marker-6 contract
//! through this module and no other. An edit is a typed operation on the document of one file; the writer
//! checks the revision that the caller read, builds the whole new tree in memory and assembles it, and only
//! then writes the changed files through the repository boundary. A stale, invalid or unsafe edit writes
//! nothing and the last confirmed state stays. The writer does not claim a crash-atomic change of several
//! files: each file is replaced whole by the store, and an edit changes exactly one file (the API has no
//! place for a second). All writers hold one
//! advisory lock of the store from the first read to the last write, so two edits from one revision cannot
//! both apply: the second finds the new revision and is `stale`.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::effect::ContractMode;
use crate::grammar::parse::{parse_layout_document, LAYOUT_SCHEMA, NODE_SCHEMA};
#[cfg(test)]
use crate::policy::TreeReader;
use crate::policy::NODE_FILE;

#[path = "writer_types.rs"]
mod types;
pub use types::{ContractStore, Receipt, WriteError, WriteFailure};
pub(crate) use types::{LAYOUT_FILE, NO_CONTRACT_REVISION};

#[path = "writer_edit.rs"]
mod edits;
use edits::Edit;

#[path = "writer_patch.rs"]
mod patch;

#[path = "writer_revision.rs"]
mod revision_read;
#[cfg(test)]
use revision_read::read_revision;
pub use revision_read::tree_revision;
use revision_read::{revision, revision_with_raw, Overlay};

/// The file of the component with this id.
fn file_of(documents: &BTreeMap<String, Value>, component: &str) -> Result<String, WriteError> {
    documents
        .iter()
        .find(|(_, document)| document["id"] == component)
        .map(|(file, _)| file.clone())
        .ok_or_else(|| WriteError::Invalid(format!("no component {component:?}")))
}

/// A directory below the repository with plain names only: no escape, no hidden part, no empty part.
fn safe_directory(directory: &str) -> Result<(), WriteError> {
    let plain = !directory.is_empty()
        && directory.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        });
    if plain {
        Ok(())
    } else {
        Err(WriteError::Unsafe(format!(
            "the directory {directory:?} is not a plain repository directory"
        )))
    }
}

fn pretty(document: &Value) -> Result<Vec<u8>, WriteError> {
    let mut bytes = serde_json::to_vec_pretty(document)
        .map_err(|error| WriteError::Invalid(error.to_string()))?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn array_append(edit: &Edit) -> Option<(Vec<patch::Step>, Value)> {
    match edit {
        Edit::AddResponsibility { text, .. } => {
            Some((vec![patch::Step::Key("responsibilities")], json!(text)))
        }
        Edit::AddForbiddenResponsibility { text, .. } => Some((
            vec![patch::Step::Key("forbidden_responsibilities")],
            json!(text),
        )),
        Edit::AddOperation {
            interface,
            operation,
            ..
        } => Some((
            vec![
                patch::Step::Key("provides"),
                patch::Step::ArrayMatch {
                    key: "id",
                    value: interface.clone(),
                },
                patch::Step::Key("operations"),
            ],
            operation.clone(),
        )),
        Edit::AddType { data_type, .. } => {
            Some((vec![patch::Step::Key("types")], data_type.clone()))
        }
        Edit::AddGrant { grant, .. } => Some((vec![patch::Step::Key("requires")], grant.clone())),
        Edit::AddRule { rule } => Some((vec![patch::Step::Key("rules")], rule.clone())),
        _ => None,
    }
}

fn patched_or_pretty(
    append: Option<(Vec<patch::Step>, Value)>,
    original: Option<&[u8]>,
    document: &Value,
) -> Result<Vec<u8>, WriteError> {
    // Only splice into existing arrays; missing arrays and non-append edits keep full formatting.
    if let (Some((path, item)), Some(original)) = (append, original) {
        if let Some(bytes) = patch::insert_into_array(original, &path, &item) {
            return Ok(bytes);
        }
    }
    pretty(document)
}

/// Apply the edit to the documents. Return the files that change, as bytes.
fn change(
    edit: Edit,
    documents: &BTreeMap<String, Value>,
    raw: &BTreeMap<String, Vec<u8>>,
) -> Result<(String, Vec<u8>), WriteError> {
    if let Some(component) = edit.component() {
        let file = file_of(documents, component)?;
        let mut document = documents[&file].clone();
        let append = array_append(&edit);
        edit.apply(&mut document)?;
        let bytes = patched_or_pretty(append, raw.get(&file).map(Vec::as_slice), &document)?;
        return Ok((file, bytes));
    }
    if edit.targets_root() {
        let mut document = documents
            .get(NODE_FILE)
            .ok_or_else(|| WriteError::Invalid(format!("no root document {NODE_FILE}")))?
            .clone();
        let append = array_append(&edit);
        edit.apply_root(&mut document)?;
        let bytes = patched_or_pretty(append, raw.get(NODE_FILE).map(Vec::as_slice), &document)?;
        return Ok((NODE_FILE.to_owned(), bytes));
    }
    match edit {
        Edit::AddComponent {
            directory,
            id,
            responsibilities,
        } => {
            safe_directory(&directory)?;
            let file = format!("{directory}/{NODE_FILE}");
            if documents.contains_key(&file) {
                return Err(WriteError::Invalid(format!("{file} exists")));
            }
            Ok((
                file,
                pretty(
                    &json!({"schema": NODE_SCHEMA, "id": id, "responsibilities": responsibilities}),
                )?,
            ))
        }
        Edit::SetLayout { positions } => {
            let known: Vec<&str> = documents
                .values()
                .filter_map(|document| document["id"].as_str())
                .collect();
            if let Some(place) = positions
                .iter()
                .find(|place| !known.contains(&place.id.as_str()))
            {
                return Err(WriteError::Invalid(format!(
                    "SM9 the layout names {:?}, which no component declares",
                    place.id
                )));
            }
            let places: Vec<Value> = positions
                .iter()
                .map(|p| json!({"id": p.id, "x": p.x, "y": p.y}))
                .collect();
            Ok((
                LAYOUT_FILE.to_owned(),
                pretty(&json!({"schema": LAYOUT_SCHEMA, "positions": places}))?,
            ))
        }
        // The other operations change the file of their component and returned above: one file for each edit.
        _ => Err(WriteError::Invalid("an edit changes one file".to_owned())),
    }
}

/// The layout file is the only changed file that the tree assembly does not read: check it here. Every node
/// file is read by the typed reader when the new tree assembles.
fn typed_layout(file: &str, bytes: &[u8]) -> Result<(), WriteError> {
    if file != LAYOUT_FILE {
        return Ok(());
    }
    parse_layout_document(bytes)
        .map(|_| ())
        .map_err(|error| WriteError::Invalid(format!("{LAYOUT_FILE}: {}", error.message)))
}

/// Apply one typed edit, given as JSON, to the contract of `store`, if the document is still at `expected`.
///
/// Nothing is written unless the revision matches, the edit is typed, and the whole new tree assembles.
///
/// # Errors
/// `Stale`, `Invalid` or `Unsafe` before the write: nothing was written. `Unsafe` after the write
/// (`unsafe after write`) and `Store` messages that say `WAS written` or `may remain` mean that the write may
/// have happened: the message says so and never claims that nothing changed. The advisory lock does not stop
/// a process that ignores it.
pub fn edit_contract(
    store: &impl ContractStore,
    expected: &str,
    edit: &[u8],
) -> Result<Receipt, WriteError> {
    let edit: Edit =
        serde_json::from_slice(edit).map_err(|error| WriteError::Invalid(error.to_string()))?;
    store
        .exclusive(|| apply(store, expected, edit))
        .map_err(|failure| match failure {
            WriteFailure::Escape => WriteError::Unsafe("the store refuses the lock".to_owned()),
            _ => WriteError::Store("the store cannot take the lock".to_owned()),
        })?
}

/// What a failed write means: nothing was written, or the write may or did happen.
fn after_write(
    failure: WriteFailure,
    file: &str,
    expected: &str,
    store: &impl ContractStore,
) -> WriteError {
    match failure {
        WriteFailure::Escape => WriteError::Unsafe(format!("the store refuses {file}")),
        WriteFailure::Unwritable => WriteError::Store(format!("the store cannot write {file}")),
        WriteFailure::Residue => WriteError::StoreAfterWrite {
            file: file.to_owned(),
            message: format!(
                "the write of {file} failed and what the writer made (a temporary file or a directory) may remain; {file} was not replaced"
            ),
        },
        WriteFailure::Leftover => WriteError::StoreAfterWrite {
            file: file.to_owned(),
            message: format!(
                "{file} WAS written, but earlier temporary files of the writer could not be removed"
            ),
        },
        WriteFailure::Misplaced => WriteError::UnsafeAfterWrite {
            file: file.to_owned(),
            message: format!(
                "{file} was renamed, but it is not at its path from the repository root (a directory moved in the window); it is in the moved directory, outside the root tree"
            ),
        },
        WriteFailure::Changed => WriteError::Stale {
            expected: expected.to_owned(),
            current: revision(store).ok().map(|(current, _)| current),
        },
    }
}

/// The work of one edit, under the lock: the revision, the new tree and the writes all read the repository as
/// it is now, so the tree that is checked is the tree that is written.
fn apply(store: &impl ContractStore, expected: &str, edit: Edit) -> Result<Receipt, WriteError> {
    let edit = match edit {
        Edit::InitContract {
            id,
            responsibilities,
        } => {
            return initialize(store, expected, &id, &responsibilities);
        }
        other => other,
    };
    let snapshot = revision_with_raw(store)?;
    if snapshot.revision != expected {
        return Err(WriteError::Stale {
            expected: expected.to_owned(),
            current: Some(snapshot.revision),
        });
    }
    let adding = matches!(&edit, Edit::AddComponent { .. });
    let (file, bytes) = change(edit, &snapshot.documents, &snapshot.raw)?;
    if adding {
        // Discovery can skip ignored or cache directories; check the store directly under the lock
        // so `add_component` never overwrites an existing hidden node file (#2442).
        match store.read(&file) {
            Ok(None) => {}
            Ok(Some(_)) => return Err(WriteError::Exists(format!("{file} exists"))),
            Err(crate::policy::ReadFailure::Unreadable) => {
                return Err(WriteError::Store(format!("{file}: cannot be read")));
            }
            Err(crate::policy::ReadFailure::Escape) => {
                return Err(WriteError::Unsafe(format!("the store refuses {file}")));
            }
            Err(crate::policy::ReadFailure::TooMany) => {
                return Err(WriteError::Store(format!("{file}: too many entries")));
            }
        }
    }
    commit(store, expected, file, bytes)
}

/// Create the root document of a new Contract, through the same grammar, validation, lock and store as every
/// edit. It never overwrites: a repository that holds a root document (of any generation) is refused.
/// The scan configuration (`archkeel.toml`) is not part of the Contract and is not written here.
fn initialize(
    store: &impl ContractStore,
    expected: &str,
    id: &str,
    responsibilities: &[String],
) -> Result<Receipt, WriteError> {
    match store.read(NODE_FILE) {
        Ok(None) => {}
        Ok(Some(_)) => {
            return Err(WriteError::Exists(format!(
                "{NODE_FILE} exists: init_contract creates a Contract and never overwrites one"
            )));
        }
        Err(failure) => return Err(WriteError::Store(format!("{NODE_FILE}: {failure:?}"))),
    }
    if expected != NO_CONTRACT_REVISION {
        return Err(WriteError::Invalid(format!(
            "init_contract expects the revision {NO_CONTRACT_REVISION:?}"
        )));
    }
    let bytes = pretty(&json!({
        "schema": NODE_SCHEMA,
        "id": id,
        "responsibilities": responsibilities,
        "contract_mode": ContractMode::Structural,
    }))?;
    commit(store, expected, NODE_FILE.to_owned(), bytes)
}

/// Validate the whole new tree, write the one file, and report what is known. A failure after the write says so.
fn commit(
    store: &impl ContractStore,
    expected: &str,
    file: String,
    bytes: Vec<u8>,
) -> Result<Receipt, WriteError> {
    typed_layout(&file, &bytes)?;
    let overlay = Overlay {
        base: store,
        files: BTreeMap::from([(file.clone(), bytes.clone())]),
    };
    // The revision of the tree that is about to exist. After the write the answer needs no further read: a
    // read after the commit could exhaust the shared read budget and make a written edit look failed.
    let (revision, _) = revision(&overlay)?;
    store
        .write(&file, &bytes)
        .map_err(|failure| after_write(failure, &file, expected, store))?;
    Ok(Receipt {
        revision,
        files: vec![file],
    })
}

#[cfg(test)]
#[path = "../tests/unit/writer_patch_tests.rs"]
mod patch_tests;
#[cfg(test)]
#[path = "../tests/unit/writer_snapshot_tests.rs"]
mod snapshot_tests;
#[cfg(test)]
#[path = "../tests/unit/writer_tests.rs"]
mod tests;
