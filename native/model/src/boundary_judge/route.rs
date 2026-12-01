// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report cause of an import route that cannot be followed.

use crate::boundary_facts::RouteBlock;

/// Why a position or an entry of a facade is not decided by syntax. The causes are closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GapCause {
    /// A position with no annotation.
    MissingAnnotation,
    /// An annotation that is a string naming a type that the syntax does not resolve.
    ForwardReference,
    /// A user generic: its arguments are not decided by syntax.
    Generic,
    /// A type alias: its target is not read.
    Alias,
    /// A dotted name that no import binding resolves.
    DottedName,
    /// A type outside the scan.
    ExternalType,
    /// A name that no binding of the module resolves.
    UnresolvedName,
    /// A method annotation evaluated in a class namespace (#1523).
    LazyClassNamespace,
    /// An `Any` type, which proves nothing about its content.
    AnyType,
    /// A class whose fields the rule would walk.
    FieldWalk,
    /// An allowance that the rule does not read.
    AllowanceNotRead,
    /// A surface that a class inherits from a base that the scan does not read.
    InheritedSurface,
    /// A member of the surface that has no record.
    MemberNoRecord,
    /// A name with no record in the scan.
    NoRecord,
    /// An import whose source binding is not proved unique.
    SourceBindingNotUnique,
    /// More than one import record for a source binding.
    MultipleImports,
    /// An import outside module level or under `TYPE_CHECKING`.
    ImportScope,
    /// A route that reaches the hop limit.
    RouteHopLimit,
    /// An entry of a facade that does not resolve.
    UnresolvedFacadeEntry,
    /// A facade whose exports are computed at run time.
    DynamicExports,
    /// A collector that does not write the shapes of types.
    ShapesNotWritten,
    /// Any other reason that syntax does not decide.
    Other,
}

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
