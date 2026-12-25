// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The statements that a linked collector makes about its own reply (AD-500, AD-749, AD-1116).
//! A wire reply carries none.

use crate::ids::ModuleName;

/// Whether a documented profile limit applies to this collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
pub enum LimitSupport {
    /// The collector supports it.
    Supported,
    /// The collector does not support it.
    Unsupported,
}

/// The profile differences that the linked collector can state for its own reply.
/// These statements never replace coverage gaps or a rule's scope proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
pub struct ProfileLimits {
    /// Whether the profile reads the imported names of a dependency.
    pub dependency_symbols: LimitSupport,
    /// Whether the profile reads the types of an interface.
    pub interface_boundary: LimitSupport,
    /// Whether the profile states the publication surface of each import without the names of
    /// every dependency (AD-749): each name that the import binds with the first hop of its
    /// route, or else a record without a name and without known names, which binds every name
    /// of its target module; whether each route is complete; and each name that a re-export
    /// publishes outside the package. A `public` symbol entry is then read by
    /// `interface_boundary` alone. A profile with `dependency_symbols` needs no such statement.
    pub publication_surface: LimitSupport,
}

/// How much of a requested evidence stream the producer collected.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    ::serde::Serialize,
    ::serde::Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CollectionState {
    /// The caller did not request this stream.
    NotRequested,
    /// The producer does not support this stream.
    Unsupported,
    /// The producer did not cover all requested inputs. Observations still apply.
    Partial,
    /// The producer covered the requested inputs, including when there are no observations.
    Complete,
}

/// Coverage of the evidence streams that have separate collection conditions.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    ::serde::Serialize,
    ::serde::Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ScopeStates {
    /// Coverage of the selected source and its dependencies.
    pub source: CollectionState,
    /// Coverage of observed runtime windows.
    pub windows: CollectionState,
    /// Coverage of optional source call navigation.
    pub source_calls: CollectionState,
}

/// An excluded file and the module identity the linked collector assigns to its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExcludedSource {
    /// The repository-relative path.
    pub path: String,
    /// None when the collector cannot name a module for this path.
    pub module: Option<ModuleName>,
}

/// A selected file with no module of its own: its facts belong to `owner` (AD-468).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedFile {
    /// The path of the file, relative to the root.
    pub rel_path: String,
    /// The module that holds it.
    pub module: ModuleName,
    /// The module that owns the facts of the file.
    pub owner: ModuleName,
}
