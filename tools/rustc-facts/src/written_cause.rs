// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Causes that prevent a written site from binding.

pub(super) enum Cause {
    ClosureCall,
    BoundCallback { field: bool, signature: String },
    GenericOrVirtual,
    MacroGenerated,
    NoTypeck,
    UnresolvedBinding,
    UnresolvedOperation,
    UnvisitedCompiledItem,
}

impl Cause {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::ClosureCall => "closure_call",
            Self::BoundCallback { .. } | Self::GenericOrVirtual => "generic_or_virtual",
            Self::MacroGenerated => "macro_generated",
            Self::NoTypeck => "no_typeck",
            Self::UnresolvedBinding => "unresolved_binding",
            Self::UnresolvedOperation => "unresolved_operation",
            Self::UnvisitedCompiledItem => "unvisited_compiled_item",
        }
    }
}
