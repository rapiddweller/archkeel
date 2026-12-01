// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The syntax gaps and rejected leaves of a boundary type position.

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
    /// A method annotation that is evaluated late, in a class namespace that can hold the name
    /// (#1523).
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
    /// The word of the cause in a row of the report.
    pub fn as_str(self) -> &'static str {
        match self {
            GapCause::MissingAnnotation => "missing_annotation",
            GapCause::ForwardReference => "forward_reference",
            GapCause::Generic => "generic",
            GapCause::Alias => "alias",
            GapCause::DottedName => "dotted_name",
            GapCause::ExternalType => "external_type",
            GapCause::UnresolvedName => "unresolved_name",
            GapCause::LazyClassNamespace => "lazy_class_namespace",
            GapCause::AnyType => "any_type",
            GapCause::FieldWalk => "field_walk",
            GapCause::AllowanceNotRead => "allowance_not_read",
            GapCause::InheritedSurface => "inherited_surface",
            GapCause::MemberNoRecord => "member_no_record",
            GapCause::NoRecord => "no_record",
            GapCause::SourceBindingNotUnique => "source_binding_not_unique",
            GapCause::MultipleImports => "multiple_imports",
            GapCause::ImportScope => "import_scope",
            GapCause::RouteHopLimit => "route_hop_limit",
            GapCause::UnresolvedFacadeEntry => "unresolved_facade_entry",
            GapCause::DynamicExports => "dynamic_exports",
            GapCause::ShapesNotWritten => "shapes_not_written",
            GapCause::Other => "other",
        }
    }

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

/// What the user can do about a late class annotation (#1523). The shell says it in the words of
/// the language of the scan.
const LATE_REMEDY: &str = "the class namespace can hold the name when the annotation is \
    evaluated: narrow the version range of the project, make the annotations strings, or remove \
    the namespace write";

/// One named gap: a position or an entry that syntax does not decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GapRow {
    /// The facade position or entry that the gap is about.
    pub subject: String,
    /// The closed cause of the gap.
    pub cause: GapCause,
    /// The written detail of the gap.
    pub text: String,
}

impl GapRow {
    /// The reason of the row: the cause and the written text.
    pub fn reason(&self) -> String {
        let reason = format!("{}: {}", self.cause.as_str(), self.text);
        let remedy = match self.cause {
            GapCause::LazyClassNamespace => LATE_REMEDY,
            GapCause::SourceBindingNotUnique => {
                "Check for other bindings. Check whether the scan withholds the source module."
            }
            GapCause::MultipleImports => "Give the exported name one import binding.",
            GapCause::ImportScope => "Use an unconditional module-level import.",
            GapCause::RouteHopLimit => "Shorten the import route to the definition.",
            _ => return reason,
        };
        format!("{reason} ({remedy})")
    }
}
