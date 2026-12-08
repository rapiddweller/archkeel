// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names of the scope proof (slice S4, AD-378): a cause that makes the scope of a run
//! incomplete, and a part of the proof that the core cannot read. `proof.rs` finds them; a
//! `Reason` carries them.

use std::collections::HashSet;
use std::fmt;

use archkeel_facts::reason::GapKind;

use crate::causes_interface::{write_preview, HeldImport, HELD_SHOWN};
use crate::coverage::PairOrigin;
/// A cause that holds a rule or makes the scope of a run incomplete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Unallowed module-pair gaps that can change the rule, or every such gap for the run (AD-384).
    PairGaps(Held),
    /// Dropped profile gaps that can change the rule or a rule of the run (AD-418).
    AllowedPairGaps(Held),
    /// Gaps whose effect meets what the rule reads, or every such gap for the run (AD-564).
    ScopedGaps(crate::gap_class::Scoped),
    /// The host could not read the head or the state of the work tree.
    WorkTree,
    /// The collector runtime does not satisfy its declared requirement.
    Runtime,
    /// The reply does not come from the bundled collector. The core verifies no pin of an
    /// external collector, so a pinned one is untrusted too (AD-344, AD-388).
    Producer,
    /// A profile limit of the contract: the subject that it names.
    ProfileLimit(String),
    /// A `layer_order` rule whose components have no layer of its order: the rule id.
    LayerMetadata(String),
    /// A rule side that matches no module: the rule id.
    NoRuleSubjects(String),
    /// A dependency rule whose two sides lie in different profiles: no import fact joins two languages, so the
    /// edge is declared and not measured (AD-3432). The rule id.
    CrossProfileEdge(String),
    /// A dynamic import that the collector could not resolve reaches the rule.
    DynamicImport,
    /// Imports that the rule names whose used names the reply does not prove (their number).
    Undecided(usize),
    /// The receipt of the rule is not complete: why (slice S7, AD-384).
    Receipt(&'static str),
    /// Written Rust sites whose compiler binding is not proved.
    WrittenSites(Vec<HeldImport>),
    /// The compiler facts were configured and the check failed for this typed cause (AD-2260
    /// rule 14): the evidence is missing, so the rule is UNKNOWN.
    FactsFailed(archkeel_facts::type_reach::RefusalCause),
    /// A written form can hide a site of a construct that the rule forbids, in a module that the
    /// rule judges (#1537): the construct and the first such module, as `construct in module`.
    UnseenForm(String),
    /// A component of an inside contract claims a package or a module outside its parent: the
    /// parent key of the mount (`inside_source_domain_incomplete`, AD-385).
    InsideSourceDomain(String),
    /// A component names a module outside the namespace of the settings: the reference engine
    /// refuses such a contract (AD-450).
    OutsideNamespace(String),
    /// A file without a module of its own whose path module and owner module have other
    /// components (AD-468): the path of the file.
    OwnedFileOwner(String),
    /// The core cannot prove the dependency scope when the collector reports a coverage gap.
    DependencyScopeUnproven,
    /// A call that can create a class at run time leaves the placement of that class unproven
    /// (#1713): the site, as `path:line (callee)`.
    ClassSite(String),
    /// The missing hop of an item route that the rule needs.
    ItemRoute(Box<HeldImport>),
    /// An input or scope hold named by the request.
    InputHold(GapKind, String),
}

type PairRecord<'a> = (&'a str, &'a str, Option<&'a str>, Option<PairOrigin>);

/// The module pairs that hold a scope. Several records can name the same pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    shown: Vec<String>,
    distinct: usize,
    pairs: Vec<(String, String)>,
    ids: Vec<Option<String>>,
    origins: Vec<PairOrigin>,
}

impl Held {
    /// The gap records `(source, target)` of a reason without a bound gap ID.
    #[cfg(test)]
    pub(crate) fn of<'a>(gaps: impl Iterator<Item = (&'a str, &'a str)>) -> Option<Self> {
        Self::collect(gaps.map(|(source, target)| (source, target, None, None)))
    }

    /// Create evidence for unresolved pairs with their gap IDs.
    pub fn with_ids<'a>(gaps: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> Option<Self> {
        Self::collect(gaps.map(|(source, target, id)| (source, target, Some(id), None)))
    }

    /// Collect pair evidence in order. An empty set supplies no hold.
    pub fn collect<'a>(gaps: impl Iterator<Item = PairRecord<'a>>) -> Option<Self> {
        let mut shown = Vec::new();
        let mut pairs = Vec::new();
        let mut ids = Vec::new();
        let mut origins = Vec::new();
        let mut seen = HashSet::new();
        for (source, target, id, origin) in gaps {
            pairs.push((source.to_owned(), target.to_owned()));
            ids.push(id.map(str::to_owned));
            origins.extend(origin);
            if seen.insert((source, target)) && shown.len() < HELD_SHOWN {
                shown.push(format!("{source} -> {target}"));
            }
        }
        (!pairs.is_empty()).then_some(Self {
            shown,
            distinct: seen.len(),
            pairs,
            ids,
            origins,
        })
    }

    /// The origin of each record, in pair order, or empty when the rule does not state it.
    pub fn origins(&self) -> &[PairOrigin] {
        &self.origins
    }

    /// The number of distinct module pairs.
    pub fn count(&self) -> usize {
        self.distinct
    }

    /// Each gap record `(source, target)` that holds the rule (AD-484).
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// Each gap ID, in pair order. A named position can lack an ID.
    pub fn ids(&self) -> &[Option<String>] {
        &self.ids
    }

    /// The first pairs in the display.
    pub fn shown(&self) -> &[String] {
        &self.shown
    }

    fn write(&self, formatter: &mut fmt::Formatter<'_>, what: &str) -> fmt::Result {
        let unit = if self.distinct == 1 { "pair" } else { "pairs" };
        let records = self.pairs.len();
        write!(formatter, "{} module {unit} {what}", self.distinct)?;
        if records != self.distinct {
            write!(formatter, " (from {records} gap records)")?;
        }
        write_preview(formatter, &self.shown, self.distinct, " pairs")
    }
}

/// A part of the scope proof that the core cannot read. The rule is a named gap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A runtime requirement form or state that the core does not read.
    RuntimeRequirement,
    /// A limit of some profiles only: the subject that it names.
    ProfileLimit(String),
    /// The rule is not a rule of the contract of this model.
    ForeignRule,
    /// The contract mounts inside contracts, but the model reads no mount (AD-379, AD-385).
    MountedTree,
    /// The receipt needs the scan roots, and the request has none.
    ScanRoots,
    /// `complete_requires`: a coverage gap that the dependency scope proof of the host can
    /// accept (`ir/decisions.py` `_scoped_dependency_receipt`). Only a runtime that can carry the
    /// proof names it; for any other runtime the gap is a fact (AD-418).
    ScopedRequires,
    /// `layer_order`: the request carries no source of the contract with the parsed bytes.
    ContractSource,
    /// The receipt maps module files to directories by a rule of the profile that the core does
    /// not port (slice S7, AD-384).
    ScanLayout,
    /// `complete_requires`: the receipt scope of a rule of a kind that no slice decides
    /// (`scope_receipts_complete` reads the sources of selector rules).
    ReceiptSources,
    /// The core cannot bind the contract file of a mounted `layer_order` rule (AD-385).
    MountedLayerOrder,
    /// A mount whose parent the core does not find in the clipped contract of its owner: the
    /// parent key (AD-385). The assembly of the tree makes this case impossible today.
    MountParent(String),
}

impl Cause {
    /// A selected impl of a type that a port may publish: the publication route is not proven (#2069).
    pub fn published_impl() -> Cause {
        Cause::Receipt(
            "a selected impl of a type published through a port: the publication route is not proven (#2069)",
        )
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::PairGaps(held) => {
                held.write(formatter, "with gaps that the contract does not allow")
            }
            Cause::AllowedPairGaps(held) => held.write(
                formatter,
                "with gaps that the contract allows and that can change the rule",
            ),
            Cause::ScopedGaps(scoped) => scoped.write(formatter, HELD_SHOWN),
            Cause::WorkTree => formatter.write_str("the host could not read the work tree"),
            Cause::Runtime => {
                formatter.write_str("the collector runtime does not satisfy its requirement")
            }
            Cause::Producer => formatter.write_str(
                "the reply does not come from the bundled collector, and the collector pin \
                     is not verified by the core",
            ),
            Cause::ProfileLimit(subject) => {
                write!(formatter, "the profile cannot decide {subject}")
            }
            Cause::LayerMetadata(rule) => {
                write!(formatter, "a component of {rule} has no layer of its order")
            }
            Cause::NoRuleSubjects(rule) => write!(formatter, "the rule {rule} selects no module"),
            Cause::CrossProfileEdge(rule) => write!(
                formatter,
                "the rule {rule} needs code-level evidence of an edge between two languages; none exists"
            ),
            Cause::DynamicImport => {
                formatter.write_str("an unresolved dynamic import reaches the rule")
            }
            Cause::Undecided(count) => {
                write!(formatter, "the rule left {count} imports undecided")
            }
            Cause::ItemRoute(held) => formatter.write_str(&held.line()),
            Cause::WrittenSites(sites) => write!(formatter, "{} unresolved Rust written sites", sites.len()),
            Cause::FactsFailed(cause) => write!(
                formatter,
                "the compiler facts failed ({}): a Rust door rule needs them",
                cause.as_str()
            ),
            Cause::InputHold(_, why) => formatter.write_str(why),
            Cause::Receipt(why) => {
                write!(formatter, "the receipt of the rule is not complete: {why}")
            }
            Cause::UnseenForm(site) => write!(
                formatter,
                "a written form can hide a site of {site}: the survey does not record every site there"
            ),
            Cause::InsideSourceDomain(parent) => write!(
                formatter,
                "a component inside {parent} claims a module outside its parent"
            ),
            Cause::OutsideNamespace(reference) => write!(
                formatter,
                "the contract names {reference}, which lies outside the namespace"
            ),
            Cause::OwnedFileOwner(path) => write!(
                formatter,
                "the file {path} belongs to a module of another component than its own path"
            ),
            Cause::DependencyScopeUnproven => formatter
                .write_str("the core cannot prove the dependency scope with a coverage gap"),
            Cause::ClassSite(site) => write!(
                formatter,
                "symbol placement: a call can create a class at {site}"
            ),
        }
    }
}

impl fmt::Display for Part {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Part::RuntimeRequirement => {
                formatter.write_str("a runtime requirement that the core does not read")
            }
            Part::ProfileLimit(subject) => write!(
                formatter,
                "{subject} is a limit of some profiles; the core does not know the profile"
            ),
            Part::ForeignRule => formatter.write_str("the rule is not a rule of this model"),
            Part::MountedTree => formatter
                .write_str("the contract mounts inside contracts; this model reads no mount"),
            Part::ScanRoots => {
                formatter.write_str("the receipt needs the scan roots; the request has none")
            }
            Part::ScopedRequires => formatter.write_str(
                "a coverage gap that the dependency scope proof of complete_requires can accept",
            ),
            Part::ContractSource => {
                formatter.write_str("the request has no source of the contract bytes")
            }
            Part::ScanLayout => formatter.write_str(
                "the receipt maps the files of this profile by a rule that the core does not port",
            ),
            Part::ReceiptSources => formatter.write_str(
                "the receipt reads the source of a rule of a kind that the core does not decide",
            ),
            Part::MountedLayerOrder => formatter.write_str(
                "a layer_order rule of an inside contract cites the inside contract file; the \
                 core does not bind it",
            ),
            Part::MountParent(parent) => write!(
                formatter,
                "the parent of the mount {parent} is not in the contract of its owner"
            ),
        }
    }
}

#[cfg(test)]
#[path = "causes_tests.rs"]
mod tests;
