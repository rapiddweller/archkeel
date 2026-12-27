// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The source of an imported name, from the evidence of the part that imports it (#3055).

use archkeel_facts::language::Library;

use crate::{Graph, Resolved};

impl Graph {
    /// The library `name` as `module` imports it, with the target kind that the collector proved (#3055). A
    /// proven builtin is of the standard library of the language of the part of `module`. Any other target reads
    /// the name list of the part: listed, it is of the standard library, else of the package ecosystem of that
    /// language. `None` for a module of no profile.
    pub fn library(&self, module: &str, name: &str, resolved: &Resolved) -> Option<Library> {
        let part = self.evidence_of(module)?;
        // A compiler site names a sysroot crate as an external crate, so only a builtin is a proof of its kind.
        let standard = matches!(resolved, Resolved::Builtin) || part.settings().standard(name);
        Some(part.observed().analysis().library(standard))
    }

    /// The package ecosystem of the language of `module`; `None` for a module of no profile.
    pub fn registry_of(&self, module: &str) -> Option<Library> {
        self.analysis_of(module)
            .map(|analysis| analysis.library(false))
    }
}
