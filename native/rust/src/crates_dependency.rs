// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which workspace crate a dependency name of a crate stands for (AD-3425).

use archkeel_snapshot::paths::join;

use crate::crates::{Crate, Root, Workspace};

impl Workspace {
    /// The index and the library root of the one workspace crate that the dependency `name` of
    /// the crate `from` names. The name must be unique among the crates, the crate must have a
    /// library, and its directory must be the one that the manifest of `from` writes (an
    /// inherited path is relative to the workspace manifest, AD-3425). A package of the same name
    /// elsewhere is another package, and the call stays unresolved.
    pub(crate) fn dependency_library(&self, from: &Crate, name: &str) -> Option<(usize, &Root)> {
        let package = from.manifest.dependencies.get(name)?;
        let written = from.manifest.dependency_paths.get(name)?;
        let base = if written.inherited {
            from.workspace_dir.as_deref()?
        } else {
            from.dir.as_str()
        };
        let expected = crate::paths::normalize_dir(&join(base, &written.path))?;
        let mut named = self
            .crates
            .iter()
            .enumerate()
            .filter(|(_, krate)| krate.ident == *package);
        let (index, krate) = named.next()?;
        if named.next().is_some() || !krate.library || krate.dir != expected {
            return None;
        }
        Some((index, krate.primary.as_ref()?))
    }
}
