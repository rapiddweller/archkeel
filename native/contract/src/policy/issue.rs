// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The closed errors of the tree, including source errors (AD-366).

use std::fmt;

use crate::error::{ErrorKind, ParseError};
use crate::node::NODE_FILE;
use crate::policy::reference::identity;
use crate::policy::tree_reader::ReadFailure;

/// Why one declared inside cannot be mounted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueKind {
    /// The reference is not a safe repository path (`unsafe repository path`).
    UnsafePath,
    /// The scope key of the parent is a root label or the key of another mount.
    ParentIdCollision,
    /// The shell sent no bytes for the path. The shell reads the file and asks again.
    Missing,
    /// The path is the root or a mount above it (`reference cycle`).
    Cycle,
    /// An earlier mount reads the same path (`duplicate mount`).
    DuplicateMount,
    /// The bytes are not a valid contract; the kind of the parse error.
    Contract(ErrorKind),
    /// The inside holds declarations that only a root can hold. The mount stays.
    UnsupportedDeclarations,
    /// A scoped ID of the inside is an ID of the tree already.
    DeclarationIdCollision,
    /// The mount is deeper than `MAX_DEPTH` (stricter than Python, which stops without a verdict).
    TooDeep,
    /// The shell resolved the path to another file: a symbolic link (stricter than Python).
    Linked,
}

impl IssueKind {
    /// The stable name of the kind, as it is serialized.
    pub fn word(&self) -> &'static str {
        match self {
            IssueKind::UnsafePath => "unsafe_path",
            IssueKind::ParentIdCollision => "parent_id_collision",
            IssueKind::Missing => "missing",
            IssueKind::Cycle => "cycle",
            IssueKind::DuplicateMount => "duplicate_mount",
            IssueKind::Contract(ErrorKind::Invalid) => "contract_invalid",
            IssueKind::Contract(ErrorKind::Retired) => "contract_retired",
            IssueKind::Contract(ErrorKind::Version) => "contract_version",
            IssueKind::Contract(ErrorKind::Input) => "contract_input",
            IssueKind::Contract(ErrorKind::DuplicateKey) => "contract_duplicate_key",
            IssueKind::UnsupportedDeclarations => "unsupported_declarations",
            IssueKind::DeclarationIdCollision => "declaration_id_collision",
            IssueKind::TooDeep => "too_deep",
            IssueKind::Linked => "linked",
        }
    }
}

impl serde::Serialize for IssueKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.word())
    }
}

record!(
    pub(crate),
    /// One declared inside that cannot be mounted, at the JSON pointer of its `inside` field.
    TreeIssue {
        /// The kind of the value.
        #[schemars(with = "String")]
        kind: IssueKind,
        /// The JSON pointer to the place in the contract.
        pointer: String,
        /// The id of the parent element.
        parent_id: String,
        /// The path of the value.
        path: String,
        /// Why it holds or fails.
        reason: String,
    }
);

impl TreeIssue {
    pub(crate) fn new(kind: IssueKind, at: &Place, reason: impl Into<String>) -> TreeIssue {
        TreeIssue {
            kind,
            pointer: at.pointer.clone(),
            parent_id: at.parent_id.clone(),
            path: at.path.clone(),
            reason: reason.into(),
        }
    }
}

/// The place of one `inside` field: its pointer, the scope key of its component and its text.
pub(crate) struct Place {
    pub(crate) pointer: String,
    pub(crate) parent_id: String,
    pub(crate) path: String,
}

/// Which input of the shell is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceProblem {
    /// A path is not a safe repository path.
    Unsafe,
    /// Two inputs name one path.
    Duplicate,
    /// No mount reads the bytes of the path. Python never reads such bytes (stricter).
    Unmounted,
}

/// Why no tree exists. A partly assembled tree is never returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeError {
    /// The root path is not a repository path.
    UnsafeRootPath,
    /// The inputs of the shell, with the sorted paths.
    Source(SourceProblem, Vec<String>),
    /// Each declared inside that cannot be mounted, in the order of Python.
    Issues(Vec<TreeIssue>),
    /// The repository root has no directory contract file.
    MissingRoot,
    /// The repository reader refused the path.
    Read {
        /// The repository-relative file or directory.
        path: String,
        /// Why the reader refused it.
        failure: ReadFailure,
    },
    /// The directory is deeper than the tree limit.
    TooDeep {
        /// The repository-relative directory.
        path: String,
    },
    /// The node or its root policy is invalid.
    Node {
        /// The repository-relative contract file.
        path: String,
        /// The error in the contract.
        error: ParseError,
    },
    /// Two records in the tree declare the same ID.
    DuplicateId {
        /// The repeated ID.
        id: String,
        /// The first contract file that declares the ID.
        first_path: String,
        /// The next contract file that declares the ID.
        second_path: String,
    },
    /// A requirement names a component that is not in the tree.
    UnknownReference {
        /// The contract file that declares the requirement.
        path: String,
        /// The unknown component ID.
        id: String,
    },
    /// A component requires itself.
    SelfDependency {
        /// The contract file that declares the requirement.
        path: String,
        /// The component ID.
        id: String,
    },
}

impl TreeError {
    /// A mounted contract names a retired field.
    pub fn is_retired(&self) -> bool {
        matches!(self, TreeError::Node { error, .. } if error.is_retired())
            || matches!(self, TreeError::Issues(issues) if issues.iter().any(|issue|
            issue.kind == IssueKind::Contract(ErrorKind::Retired)))
    }

    /// The repository paths that the shell must still send, when each issue is a missing path.
    /// The shell reads them and calls `assemble_tree` again; any other error gives `None`.
    pub fn missing_paths(&self) -> Option<Vec<String>> {
        let TreeError::Issues(issues) = self else {
            return None;
        };
        let paths: Option<std::collections::BTreeSet<String>> = issues
            .iter()
            .map(|item| {
                (item.kind == IssueKind::Missing)
                    .then(|| identity(&item.path))
                    .flatten()
            })
            .collect();
        paths.map(|found| found.into_iter().collect())
    }
}

impl fmt::Display for TreeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TreeError::UnsafeRootPath => formatter.write_str("unsafe root contract path"),
            TreeError::Source(problem, paths) => {
                write!(formatter, "{problem:?} inputs: {}", paths.join(", "))
            }
            TreeError::Issues(issues) => {
                let lines: Vec<String> = issues
                    .iter()
                    .map(|item| {
                        format!(
                            "inside {:?} at {}: {}",
                            item.path, item.pointer, item.reason
                        )
                    })
                    .collect();
                formatter.write_str(&lines.join("; "))
            }
            TreeError::MissingRoot => write!(formatter, "missing root {NODE_FILE}"),
            TreeError::Read { path, failure } => write!(formatter, "{path:?}: {failure:?}"),
            TreeError::TooDeep { path } => write!(formatter, "directory {path:?} is too deep"),
            TreeError::Node { path, error } => write!(formatter, "{path:?}: {error}"),
            TreeError::DuplicateId {
                id,
                first_path,
                second_path,
            } => write!(
                formatter,
                "contract ID {id:?} repeats in {first_path:?} and {second_path:?}"
            ),
            TreeError::UnknownReference { path, id } => {
                write!(formatter, "{path:?}: requires unknown component {id:?}")
            }
            TreeError::SelfDependency { path, id } => {
                write!(formatter, "{path:?}: component {id:?} requires itself")
            }
        }
    }
}

impl std::error::Error for TreeError {}
