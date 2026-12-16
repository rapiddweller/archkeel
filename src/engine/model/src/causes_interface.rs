// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The interface part of the causes: what the core cannot decide for an `interface_boundary`
//! import, and the held imports that a rule lists. A leaf of `causes`; it imports nothing from it.

use std::collections::BTreeMap;
use std::fmt;

use archkeel_facts::{door::UnresolvedCause, vocab::RouteWithheld};

/// The pairs and imports that a hold shows.
pub(crate) const HELD_SHOWN: usize = 5;
/// The imports that a hold keeps.
pub(crate) const HELD_KEPT: usize = 50_000;

pub(crate) fn write_preview(
    f: &mut fmt::Formatter<'_>,
    lines: &[String],
    total: usize,
    suffix: &str,
) -> fmt::Result {
    let shown = lines.len();
    if total > shown {
        write!(f, " (showing {shown})")?;
    }
    write!(f, ": {}", lines.join(", "))?;
    match total - shown {
        0 => Ok(()),
        more => write!(f, " and {more} more{suffix}"),
    }
}

/// A missing fact of the interface import verdict, not a lifecycle diagnosis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InterfaceGap {
    /// The binding of the import is not read.
    UnreadBinding,
    /// The route by which the target publishes the name is not proven.
    PublicationRoute,
    /// A withheld facade route could refer to a declared constant.
    ConstantPublicationRoute,
    /// The published surface of the target is not read.
    PublicationSurface,
    /// The type that the interface publishes is not proven.
    TypePublication,
}

impl InterfaceGap {
    /// The word of the gap in the frame.
    pub fn word(self) -> &'static str {
        match self {
            Self::UnreadBinding => "unread_binding",
            Self::PublicationRoute | Self::ConstantPublicationRoute => "publication_route",
            Self::PublicationSurface => "publication_surface",
            Self::TypePublication => "type_publication",
        }
    }

    /// The short form of the gap, as one import reads it.
    pub fn form(&self) -> &'static str {
        match self {
            Self::UnreadBinding => "unread import binding",
            Self::PublicationRoute => "unproven publication route",
            Self::ConstantPublicationRoute => "unproven constant publication route",
            Self::PublicationSurface => "incomplete publication surface",
            Self::TypePublication => "unproven named type publication",
        }
    }
}

impl fmt::Display for InterfaceGap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "interface_boundary: {}", self.form())
    }
}

/// One import that an `interface_boundary` rule could not decide, with the gap and the cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldImport {
    /// The missing fact of the verdict.
    pub gap: InterfaceGap,
    /// The importing module.
    pub source: String,
    /// The module that the import names.
    pub target: String,
    /// The imported name.
    pub name: Option<String>,
    /// The cause that the collector states for the withheld route, and the module or hop it names.
    pub cause: Option<(RouteWithheld, Option<String>)>,
    /// The missing compiler evidence for a written site.
    pub written_cause: Option<UnresolvedCause>,
    /// The identity of an unlocated written site.
    pub site_id: Option<String>,
    /// The evidence ids of the import.
    pub evidence: Vec<String>,
}
impl HeldImport {
    /// The text of the import as one line of the hold.
    pub(crate) fn line(&self) -> String {
        let name = (self.name.as_ref())
            .map(|n| format!(":{n}"))
            .unwrap_or_default();
        let cause = match &self.cause {
            None => String::new(),
            Some((cause, at)) => {
                let at = (at.as_ref()).map(|at| format!(" {at}")).unwrap_or_default();
                format!(", {}{at}", cause.as_str())
            }
        };
        format!(
            "{} -> {}{name} ({}{cause})",
            self.source,
            self.target,
            self.gap.form()
        )
    }
}

/// The imports that an `interface_boundary` rule could not decide. The gap of the first one is the
/// stable key of the reason; the display lists the imports (#1963).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfaceHold {
    gap: InterfaceGap,
    imports: Vec<HeldImport>,
    classes: BTreeMap<(InterfaceGap, Option<RouteWithheld>), usize>,
    places: BTreeMap<(RouteWithheld, String), usize>,
}

impl InterfaceHold {
    /// A hold with no import: the gap holds the rule before any import is read.
    pub fn bare(gap: InterfaceGap) -> InterfaceHold {
        InterfaceHold {
            gap,
            imports: Vec::new(),
            classes: BTreeMap::new(),
            places: BTreeMap::new(),
        }
    }

    /// The hold of the undecided imports, or `None` for no import.
    pub fn of(undecided: impl Iterator<Item = HeldImport>) -> Option<InterfaceHold> {
        let mut found: Option<InterfaceHold> = None;
        for held in undecided {
            let hold: &mut InterfaceHold =
                found.get_or_insert_with(|| InterfaceHold::bare(held.gap));
            let class = held.cause.as_ref().map(|(cause, _)| *cause);
            *hold.classes.entry((held.gap, class)).or_default() += 1;
            if let Some((cause, Some(at))) = &held.cause {
                *hold.places.entry((*cause, at.clone())).or_default() += 1;
            }
            hold.imports.push(held);
        }
        found
    }

    /// The gap of the first undecided import.
    pub fn gap(&self) -> InterfaceGap {
        self.gap
    }

    /// The number of undecided imports.
    pub fn total(&self) -> usize {
        self.imports.len()
    }

    /// The undecided imports in the compact explanation.
    pub fn imports(&self) -> &[HeldImport] {
        &self.imports[..self.total().min(HELD_KEPT)]
    }

    /// Every undecided import for the audit.
    pub fn all_imports(&self) -> &[HeldImport] {
        &self.imports
    }

    /// The places that the causes name, with the number of undecided imports for each.
    pub fn places(&self) -> impl Iterator<Item = (RouteWithheld, &str, usize)> + '_ {
        let each = self.places.iter();
        each.map(|((cause, at), count)| (*cause, at.as_str(), *count))
    }

    /// The count of undecided imports for each gap and class.
    pub fn classes(
        &self,
    ) -> impl Iterator<Item = (InterfaceGap, Option<RouteWithheld>, usize)> + '_ {
        self.classes
            .iter()
            .map(|((gap, class), count)| (*gap, *class, *count))
    }
}

impl fmt::Display for InterfaceHold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.gap)?;
        let total = self.total();
        if total == 0 {
            return Ok(());
        }
        let unit = if total == 1 { "import" } else { "imports" };
        write!(f, ": {total} {unit}")?;
        let lines: Vec<String> = self
            .imports
            .iter()
            .take(HELD_SHOWN)
            .map(HeldImport::line)
            .collect();
        write_preview(f, &lines, total, "")
    }
}
