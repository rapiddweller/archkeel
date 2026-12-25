// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written paths that name their module without a compiler.

use super::state::Index;
use crate::scan::{Child, Reference, Via};

impl Index<'_> {
    /// `Some(true)` when every build of `source` compiles the path, and its written names lead to
    /// `target` through `mod` declarations alone. Each module on the way is a file with its own
    /// frame or an unconditional inline module. Every other path is no proof: `None`.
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
            // Another crate: the first name does not prove which one (#3118).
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
        let scan = &to.module.scan;
        let mut inline = Vec::new();
        let unproven = below.split('.').skip(1).any(|name| {
            // The target of a `mod` file with its own frame is that file, never this one.
            let without_frame =
                |child: &Child| child.name.as_str() == name && child.inline == inline;
            let declared = scan.children.iter().any(without_frame);
            inline.push(name.to_owned());
            declared || scan.conditional_inlines.contains(&inline)
        });
        ((below.is_empty() || below.starts_with('.')) && !unproven).then_some(true)
    }
}
