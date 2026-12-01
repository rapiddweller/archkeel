// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report cause of an import route that cannot be followed.

use super::GapCause;
use crate::boundary_facts::RouteBlock;

impl GapCause {
    /// The report cause and detail for a route that the model could not follow.
    pub(crate) fn blocked(
        qualified: &str,
        (block, sites): (RouteBlock, &[String]),
    ) -> (Self, String) {
        let (cause, detail) = match block {
            RouteBlock::SourceBindingNotUnique => (
                Self::SourceBindingNotUnique,
                "source binding not proved unique",
            ),
            RouteBlock::UnreadTargetBinding => (
                Self::UnresolvedName,
                "written target binding not proved unique",
            ),
            RouteBlock::MultipleImports => (
                Self::MultipleImports,
                "the scan records more than one import for this name",
            ),
            RouteBlock::NonModuleImport => (Self::ImportScope, "import is outside module level"),
            RouteBlock::TypeCheckingImport => (Self::ImportScope, "import is under TYPE_CHECKING"),
            RouteBlock::HopLimit => (
                Self::RouteHopLimit,
                "the import route reached the hop limit",
            ),
        };
        let mut text = format!("{qualified}: {detail}");
        if !sites.is_empty() {
            let cites = sites.join(", ");
            text.push_str(&format!(" (import evidence: {cites})"));
        }
        (cause, text)
    }
}
