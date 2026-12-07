// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The refusals of the join of a system graph. The join infers nothing: no collector marks an import of another part
//! external with the module name of that part (Python and Dart read targets by module, TypeScript reports a gap, a Rust
//! workspace crate is local), so an inference that would turn such an import local has no consumer. The Model owns
//! topology, so this lives beside the graph assembly.

use std::collections::BTreeMap;

/// Why a set of parts cannot be joined. Each is a named refusal, never a reduced scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinRefusal {
    /// A system with no part has no graph.
    NoParts,
    /// Two parts have different profiles (languages): each profile is joined separately.
    ProfileMismatch {
        /// The two parts.
        parts: [usize; 2],
    },
    /// A part carries one import set for each build configuration: a union of them reads edges that never co-exist.
    PerConfigurationImports {
        /// The part.
        part: usize,
    },
    /// The union has more rows than a table holds.
    Capacity(String),
    /// Two parts hold a module of the same name: their identity scopes would blur, and an external import that
    /// names the module would have two targets.
    DuplicateModule {
        /// The module name.
        module: String,
        /// The two parts that hold it.
        parts: [usize; 2],
    },
}

/// Refuse a module name that two parts hold. `modules[i]` are the module names of part `i`.
///
/// # Errors
/// A module name held by two parts.
pub fn distinct_modules(modules: &[Vec<&str>]) -> Result<(), JoinRefusal> {
    let mut owner: BTreeMap<&str, usize> = BTreeMap::new();
    for (part, names) in modules.iter().enumerate() {
        for name in names {
            if let Some(first) = owner.insert(name, part).filter(|first| *first != part) {
                return Err(JoinRefusal::DuplicateModule {
                    module: (*name).to_owned(),
                    parts: [first, part],
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "graph_join_tests.rs"]
mod tests;
