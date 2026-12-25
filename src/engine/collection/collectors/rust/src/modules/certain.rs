// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written paths that name their module without a compiler.

use super::state::{Frame, Index};
use crate::resolve::{classify, Found, Named};
use crate::scan::{Reference, Via};

impl Index<'_> {
    /// `Some(true)` when every build of `source` compiles the path, and its written names lead to
    /// `target` through `mod` declarations alone. A path through a `use`, a
    /// re-export, or a module that a condition can remove, is no proof: `None`.
    pub(crate) fn written_route(
        &self,
        source: &str,
        reference: &Reference,
        target: &str,
    ) -> Option<bool> {
        let (from, to) = (self.frame(source)?, self.frame(target)?);
        let conditional = [from, to]
            .iter()
            .any(|frame| frame.module.gated || frame.module.test_build);
        let published = matches!(
            reference.via,
            Via::Use { reexport: true, .. } | Via::Glob { reexport: true, .. }
        );
        if !reference.plain || published || conditional {
            return None;
        }
        let mut names = reference.names.as_slice();
        let mut at = match names.split_first()? {
            (first, rest) if first == "crate" => {
                names = rest;
                from.module.target.clone()
            }
            (first, _) if first == "self" || first == "super" => from.lexical_at(&reference.scope),
            (first, rest) if self.names_dependency(from, reference, first, to) => {
                names = rest;
                to.module.target.clone()
            }
            _ => return None,
        };
        for name in names {
            match name.as_str() {
                "self" => {}
                "super" => at.truncate(at.rfind('.')?),
                name => {
                    at.push('.');
                    at.push_str(name);
                }
            }
        }
        let below = at.strip_prefix(target)?;
        (below.is_empty() || below.starts_with('.')).then_some(true)
    }

    /// Whether `first` can only mean the crate of `to`, a dependency of `from`.
    ///
    /// From edition 2018 on, a `use` path or a `::` path takes the dependency unless the file
    /// declares the name, or an `extern crate` of the crate root does. A glob, a macro or an
    /// `include!` that brings the same name is a compile error there, and a generic parameter
    /// cannot start such a path.
    fn names_dependency(
        &self,
        from: &Frame<'_>,
        reference: &Reference,
        first: &str,
        to: &Frame<'_>,
    ) -> bool {
        let krate = from.krate();
        let imported = matches!(reference.via, Via::Use { .. } | Via::Glob { .. });
        let Some(root) = self.frame(&from.module.target) else {
            return false;
        };
        if !(imported || reference.absolute)
            || !krate.manifest.has_extern_prelude()
            || root.module.scan.names.contains(first)
            || to.krate().manifest.lib_name.is_some()
        {
            return false;
        }
        let Some(Found::Edge(Named::Package { written, .. })) =
            classify(first, krate, &from.module.scan.names, false)
        else {
            return false;
        };
        matches!(self.workspace().member_of(krate, &written), Ok(Some(member)) if member.module == to.module.target)
    }
}
