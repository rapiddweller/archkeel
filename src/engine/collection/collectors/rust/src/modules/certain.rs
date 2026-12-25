// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written paths that name their module without a compiler.

use super::state::Index;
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
            // Another crate. Rust prefers a module of that name, which a glob or a macro can bring.
            (_, rest) if from.module.target != to.module.target => {
                let scan = &from.module.scan;
                let unread = scan.module_macros || scan.body_macros || !scan.includes.is_empty();
                if !reference.absolute && (unread || from.globs().next().is_some()) {
                    return None;
                }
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
}
