// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report cause of an import route that cannot be followed.

use crate::boundary_facts::RouteBlock;

pub(super) fn detail(block: RouteBlock) -> &'static str {
    match block {
        RouteBlock::SourceBindingNotUnique => "source binding not proved unique",
        RouteBlock::UnreadTargetBinding => "written target binding not proved unique",
        RouteBlock::MultipleImports => "the scan records more than one import for this name",
        RouteBlock::NonModuleImport => "import is outside module level",
        RouteBlock::TypeCheckingImport => "import is under TYPE_CHECKING",
        RouteBlock::HopLimit => "the import route reached the hop limit",
    }
}
