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

use serde::Deserialize;
use serde_json::{json, Value};

use crate::model::ContractDigest;
use crate::node6_parse::{parse_layout6, LAYOUT6_SCHEMA, NODE6_SCHEMA};
use crate::policy::{assemble_directory_tree, ContractTree, ReadFailure, TreeReader, NODE_FILE};

/// The layout file beside the root node: positions only, outside the authorization identity.
pub const LAYOUT_FILE: &str = ".archkeel.layout.json";

/// Why a file could not be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteFailure {
    /// The path escapes the repository or uses a symbolic link.
    Escape,
    /// The store cannot write the file.
    Unwritable,
    /// The target or a parent directory changed between the check and the rename.
    Changed,
    /// The write failed and the temporary file of the writer could not be removed.
    Residue,
    /// The rename succeeded, but the file is not at its path from the root.
    Misplaced,
    /// The write is done; earlier temporary files of this file could not be removed.
    Leftover,
}

/// A repository that the writer can read and change. The store owns the safety of its paths.
pub trait ContractStore: TreeReader {
    /// Replace or create one repository-relative file with these bytes. Parent directories are created.
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure>;

    /// Run `work` while this process holds the one exclusive lock of the contract. The writer reads, checks and
    /// writes inside it.
    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure>;
}

/// Why an edit changed nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The document changed after the caller read it. Nothing was written.
    Stale {
        /// The revision the caller holds.
        expected: String,
        /// The revision on disk, when it could be read.
        current: Option<String>,
    },
    /// The edit or the resulting tree is not valid: the reason, as the reader words it.
    Invalid(String),
    /// A path of the edit is not safe, or the store refused it. Nothing was written.
    Unsafe(String),
    /// A Contract exists already: `init_contract` never overwrites one. Nothing was written.
    Exists(String),
    /// The rename happened, and the file is not at its path from the root. The write DID happen.
    UnsafeAfterWrite {
        /// The repository-relative file that the writer replaced.
        file: String,
        /// What is known.
        message: String,
    },
    /// The store failed before the write. Nothing was written.
    Store(String),
    /// The store failed at or after the write: the write may or did happen (a temporary file may remain, or
    /// the new revision could not be read).
    StoreAfterWrite {
        /// The repository-relative file that the writer was writing.
        file: String,
        /// What is known.
        message: String,
    },
}

/// The result of an applied edit: the new revision and the files that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    /// The revision of the document after the edit.
    pub revision: String,
    /// The repository-relative files that the edit wrote.
    pub files: Vec<String>,
}

/// One position of the layout file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    id: String,
    x: f64,
    y: f64,
}

/// The revision of a repository that holds no Contract: what `init_contract` expects.
pub const NO_CONTRACT_REVISION: &str = "none";

/// A typed edit. One operation changes one file.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    /// Create the root document of a new Contract. It refuses when a Contract exists.
    InitContract {
        id: String,
        responsibilities: Vec<String>,
    },
    AddComponent {
        directory: String,
        id: String,
        responsibilities: Vec<String>,
    },
    AddResponsibility {
        component: String,
        text: String,
    },
    RemoveResponsibility {
        component: String,
        text: String,
    },
    AddInterface {
        component: String,
        id: String,
        operation: Value,
    },
    AddOperation {
        component: String,
        interface: String,
        operation: Value,
    },
    AddType {
        component: String,
        data_type: Value,
    },
    AddGrant {
        component: String,
        grant: Value,
    },
    SetLayout {
        positions: Vec<Place>,
    },
}

/// The tree as the caller sees it: the files, with the changed ones replaced.
struct Overlay<'a, S> {
    base: &'a S,
    files: BTreeMap<String, Vec<u8>>,
}

impl<S: TreeReader> TreeReader for Overlay<'_, S> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        if let Some(bytes) = self.files.get(path) {
            return Ok(Some(bytes.clone()));
        }
        match self.base.read(path) {
            // A directory that only the edit creates does not exist in the repository yet: no file is there.
            Err(ReadFailure::Unreadable) => {
                let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
                let below = format!("{parent}/");
                if !parent.is_empty() && self.files.keys().any(|file| file.starts_with(&below)) {
                    Ok(None)
                } else {
                    Err(ReadFailure::Unreadable)
                }
            }
            other => other,
        }
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let created = !dir.is_empty()
            && self
                .files
                .keys()
                .any(|file| file.starts_with(&format!("{dir}/")));
        let held = match self.base.child_dirs(dir) {
            Err(ReadFailure::Unreadable) if created => Vec::new(),
            other => other?,
        };
        let mut dirs: std::collections::BTreeSet<String> = held.into_iter().collect();
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        for file in self.files.keys() {
            let Some(rest) = file.strip_prefix(&prefix) else {
                continue;
            };
            if let Some((child, _)) = rest.split_once('/') {
                dirs.insert(format!("{prefix}{child}"));
            }
        }
        Ok(dirs.into_iter().collect())
    }
}

/// The revision of the document: the node files, and the layout file beside them.
fn revision(reader: &impl TreeReader) -> Result<(String, BTreeMap<String, Value>), WriteError> {
    let tree =
        assemble_directory_tree(reader).map_err(|error| WriteError::Invalid(error.to_string()))?;
    revision_of(&tree, reader)
}

/// The revision of an assembled tree: its node files come from THAT tree, not from a second read, so the
/// revision and the documents of one answer describe one snapshot. Only the layout file is read here.
///
/// # Errors
/// A store that cannot read the layout file, or a tree that is not a marker-6 document.
pub fn tree_revision(tree: &ContractTree, reader: &impl TreeReader) -> Result<String, WriteError> {
    revision_of(tree, reader).map(|(revision, _)| revision)
}

fn revision_of(
    tree: &ContractTree,
    reader: &impl TreeReader,
) -> Result<(String, BTreeMap<String, Value>), WriteError> {
    let layout = reader
        .read(LAYOUT_FILE)
        .map_err(|failure| WriteError::Store(format!("{failure:?}")))?
        .map_or_else(
            || "none".to_owned(),
            |bytes| ContractDigest::of_bytes(&bytes).as_text().to_owned(),
        );
    let tree_digest = tree
        .revision()
        .as_ref()
        .map(|revision| revision.digest().as_text().to_owned())
        .unwrap_or_default();
    let Some(documents) = tree.documents().clone() else {
        return Err(WriteError::Invalid(
            "the writer edits a marker-6 contract only: this tree is not one".to_owned(),
        ));
    };
    Ok((format!("{tree_digest}:{layout}"), documents))
}

/// The revision that a caller reads before an edit, and the documents it shows.
///
/// # Errors
/// A tree that does not assemble, or a store that cannot read.
pub fn read_revision(store: &impl ContractStore) -> Result<String, WriteError> {
    revision(store).map(|(revision, _)| revision)
}

/// The file of the component with this id.
fn file_of(documents: &BTreeMap<String, Value>, component: &str) -> Result<String, WriteError> {
    documents
        .iter()
        .find(|(_, document)| document["id"] == component)
        .map(|(file, _)| file.clone())
        .ok_or_else(|| WriteError::Invalid(format!("no component {component:?}")))
}

fn list<'a>(document: &'a mut Value, key: &str) -> Result<&'a mut Vec<Value>, WriteError> {
    let object = document
        .as_object_mut()
        .ok_or_else(|| WriteError::Invalid("a node is an object".to_owned()))?;
    object
        .entry(key)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| WriteError::Invalid(format!("{key} is not a list")))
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

impl Edit {
    /// The component that this edit changes inside its own file; `None` for an edit of another kind.
    fn component(&self) -> Option<&str> {
        match self {
            Edit::AddResponsibility { component, .. }
            | Edit::RemoveResponsibility { component, .. }
            | Edit::AddInterface { component, .. }
            | Edit::AddOperation { component, .. }
            | Edit::AddType { component, .. }
            | Edit::AddGrant { component, .. } => Some(component),
            Edit::InitContract { .. } | Edit::AddComponent { .. } | Edit::SetLayout { .. } => None,
        }
    }

    /// Change the document of the component. The typed reader checks the result afterwards.
    fn apply(self, document: &mut Value) -> Result<(), WriteError> {
        match self {
            Edit::AddResponsibility { text, .. } => {
                list(document, "responsibilities")?.push(json!(text))
            }
            Edit::RemoveResponsibility { component, text } => {
                let items = list(document, "responsibilities")?;
                let before = items.len();
                items.retain(|item| item != &json!(text));
                if items.len() == before {
                    return Err(WriteError::Invalid(format!(
                        "{component:?} has no such responsibility"
                    )));
                }
            }
            Edit::AddInterface { id, operation, .. } => {
                list(document, "provides")?.push(json!({"id": id, "operations": [operation]}));
            }
            Edit::AddOperation {
                component,
                interface,
                operation,
            } => {
                let found = list(document, "provides")?
                    .iter_mut()
                    .find(|item| item["id"] == interface);
                let Some(found) = found else {
                    return Err(WriteError::Invalid(format!(
                        "{component:?} has no interface {interface:?}"
                    )));
                };
                list(found, "operations")?.push(operation);
            }
            Edit::AddType { data_type, .. } => list(document, "types")?.push(data_type),
            Edit::AddGrant { grant, .. } => list(document, "requires")?.push(grant),
            Edit::InitContract { .. } | Edit::AddComponent { .. } | Edit::SetLayout { .. } => {}
        }
        Ok(())
    }
}

fn pretty(document: &Value) -> Result<Vec<u8>, WriteError> {
    let mut bytes = serde_json::to_vec_pretty(document)
        .map_err(|error| WriteError::Invalid(error.to_string()))?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Apply the edit to the documents. Return the files that change, as bytes.
fn change(
    edit: Edit,
    documents: &BTreeMap<String, Value>,
) -> Result<(String, Vec<u8>), WriteError> {
    if let Some(component) = edit.component() {
        let file = file_of(documents, component)?;
        let mut document = documents[&file].clone();
        edit.apply(&mut document)?;
        return Ok((file, pretty(&document)?));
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
                    &json!({"schema": NODE6_SCHEMA, "id": id, "responsibilities": responsibilities}),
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
                pretty(&json!({"schema": LAYOUT6_SCHEMA, "positions": places}))?,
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
    parse_layout6(bytes)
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
    let (current, documents) = revision(store)?;
    if current != expected {
        return Err(WriteError::Stale {
            expected: expected.to_owned(),
            current: Some(current),
        });
    }
    let (file, bytes) = change(edit, &documents)?;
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
    let bytes =
        pretty(&json!({"schema": NODE6_SCHEMA, "id": id, "responsibilities": responsibilities}))?;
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
#[path = "writer_tests.rs"]
mod tests;
