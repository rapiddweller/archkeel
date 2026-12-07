// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one inference of a joined system graph: an import that one part marked external is local when its target
//! module belongs to exactly one OTHER part. The Model owns topology, so this lives beside the graph assembly.

use std::collections::BTreeMap;

use crate::imports::{Import, Resolved};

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
    /// A part holds an authority that exists only for it and that the join cannot carry: it is refused, never dropped
    /// without a word.
    PerPartAuthority {
        /// The part.
        part: usize,
        /// What it holds.
        authority: &'static str,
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

/// The part that holds each module name. Refuses a name that two parts hold.
fn owners(modules: &[Vec<&str>]) -> Result<BTreeMap<String, usize>, JoinRefusal> {
    let mut owner: BTreeMap<String, usize> = BTreeMap::new();
    for (part, names) in modules.iter().enumerate() {
        for name in names {
            if let Some(first) = owner
                .insert((*name).to_owned(), part)
                .filter(|first| *first != part)
            {
                return Err(JoinRefusal::DuplicateModule {
                    module: (*name).to_owned(),
                    parts: [first, part],
                });
            }
        }
    }
    Ok(owner)
}

/// Mark as local each external import of a part whose target module another part holds. A target that no part holds
/// stays external. `modules[i]` and `imports[i]` belong to part `i`.
///
/// # Errors
/// A module name held by two parts.
pub fn re_resolve(modules: &[Vec<&str>], imports: &mut [Vec<Import>]) -> Result<(), JoinRefusal> {
    let owner = owners(modules)?;
    for (part, list) in imports.iter_mut().enumerate() {
        for import in list.iter_mut() {
            if !matches!(import.resolved, Resolved::External(_)) {
                continue;
            }
            let other = owner
                .get(import.target_module.as_str())
                .is_some_and(|holder| *holder != part);
            if other {
                import.resolved = Resolved::Local;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "graph_join_tests.rs"]
mod tests;
