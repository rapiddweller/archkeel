// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The positions of a `boundary_types` rule (AD-550): the public entries of each component, the
//! callables that they reach, the written type of each parameter and return, and one verdict for
//! each position.
//!
//! The model names no language. A position is one parameter or the return of a function or a
//! method that a `public` entry covers, below the `source` of the rule. It is allowed, a violation
//! or a named gap. The reading never guesses what it cannot read: an entry with no record, a class
//! with a base of the repository, a member that has no record and a signature with no shape are
//! each a gap row, so a PASS needs a complete surface.

use std::collections::{BTreeSet, HashSet};

use archkeel_contract::{BoundaryAllowance, BoundaryTypes, PremiseName, RuleKind};
use archkeel_facts::standard::Wrapped;
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::{ClassKind, MethodKind};

use crate::admit::{admit_scalar, Admission, Blocker, CertifiedScalar};
use crate::boundary_facts::{
    slots_of, standard_of, wrapped_of, Callable, Class, Entry, Origin, RouteBlock, Slot, Standard,
};
use crate::boundary_judge::{judge_position, GapCause, GapRow, Leaf, Surface, NEEDS_PREMISE};
use crate::boundary_surface::{declared, entries, names, PublicEntry};
use crate::graph::Graph;
use crate::model::Model;
use crate::reason::{Hygiene, Reason, Unsupported};

/// One position that breaks the rule and has no exact exception.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    /// `<facade name>:<position>`.
    pub subject: String,
    /// The qualified name of the symbol that holds the position.
    pub qualified_name: String,
    /// The parameter name as the record writes it, or `return`.
    pub position: String,
    /// The written type.
    pub text: String,
    /// The leaves of the written type that break the rule.
    pub leaves: Vec<Leaf>,
    /// The evidence rows of the position.
    pub evidence: Vec<String>,
}

/// An exception of the contract that matches no position of the surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stale {
    /// The facade position that the exception names.
    pub subject: String,
    /// The annotation that the exception accepts.
    pub annotation: String,
}

/// What the rule reads from one run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// The number of positions that the rule read.
    pub positions: usize,
    certified_scalars: usize,
    /// The positions that break the rule.
    pub violations: Vec<Position>,
    /// The positions and entries that syntax does not decide.
    pub gaps: Vec<GapRow>,
    /// The exceptions that match no position.
    pub stale: Vec<Stale>,
    /// The positions and entries that are allowed only under the premise
    /// `standard_library_unchanged` (AD-782).
    pub assumed: BTreeSet<String>,
}

/// True for the name of a method that is part of an interface (`is_public_method_name`).
pub(crate) fn method_name(name: &str) -> bool {
    !name.starts_with('_') || (name.starts_with("__") && name.ends_with("__"))
}

/// The reading of one rule, or the reason that the reply has no shapes to read.
pub fn read(model: &Model, rule: &BoundaryTypes) -> Result<Reading, Reason> {
    let graph = model.graph();
    let Some(facts) = graph.boundary() else {
        let kind = RuleKind::BoundaryTypes;
        return Err(Reason::Unsupported(Unsupported::Rule(kind)));
    };
    let scanned: HashSet<&str> = graph.modules().iter().map(|(_, m)| m.name()).collect();
    let declared = declared(model, facts);
    let mut reader = Reader {
        graph,
        surface: Surface {
            facts,
            declared: &declared,
            scanned: &scanned,
            premise: <[PremiseName]>::contains(
                &archkeel_contract::declared_premises(model.contract()),
                &PremiseName::StandardLibraryUnchanged,
            ),
        },
        assuming: false,
        current: String::new(),
        allowances: rule.allowed_positions(),
        used: vec![false; rule.allowed_positions().len()],
        seen: HashSet::new(),
        reading: Reading::default(),
    };
    // A definition that two facades reach is named by the first: the sorted facade and name.
    let mut covered = entries(model, Some(rule));
    covered.sort_by(|a, b| (&a.module, &a.name).cmp(&(&b.module, &b.name)));
    for entry in covered {
        reader.entry(model, &entry);
    }
    reader.finish();
    Ok(reader.reading)
}

/// The receipt of the rule: it selects a module, it reads a position, and its surface has no named
/// gap. A gap holds back a PASS and decides nothing.
pub(crate) fn receipt(model: &Model, rule: &BoundaryTypes) -> Result<(), Reason> {
    if model.source_modules(rule.source().as_text()).is_empty() {
        return Err(Reason::NoSubjects);
    }
    let reading = read(model, rule)?;
    let Some(first) = reading.gaps.first() else {
        // A rule that reads no position proves nothing: the surface may be a typo of the contract.
        return if reading.positions == 0 && reading.certified_scalars == 0 {
            Err(Reason::NoSubjects)
        } else {
            Ok(())
        };
    };
    let detail = format!(
        "{} positions or entries of the public surface are named gaps; the first is {} ({})",
        reading.gaps.len(),
        first.subject,
        first.reason()
    );
    Err(Reason::Hygiene(Hygiene::new(
        "boundary_type_position",
        detail,
    )))
}

struct Reader<'a> {
    graph: &'a Graph,
    surface: Surface<'a>,
    /// True while the reader reads a form that a standard decorator gives (AD-782).
    assuming: bool,
    /// The qualified name of the callable whose positions the reader reads (#1718).
    current: String,
    allowances: &'a [BoundaryAllowance],
    used: Vec<bool>,
    seen: HashSet<String>,
    reading: Reading,
}

impl Reader<'_> {
    fn gap(&mut self, subject: String, cause: GapCause, text: &str) {
        self.reading.gaps.push(GapRow {
            subject,
            cause,
            text: text.to_owned(),
        });
    }

    fn entry(&mut self, model: &Model, entry: &PublicEntry) {
        match names(model, entry) {
            Ok(covered) => covered.iter().for_each(|name| self.name(entry, name)),
            Err(gap) => self.reading.gaps.push(gap),
        }
    }

    /// One covered name: the rule names a position by the name that the facade gives
    /// (`facade_module.name`), as the exceptions of a contract do, not by the defining module.
    fn name(&mut self, entry: &PublicEntry, name: &str) {
        if let Some(found) = admit_scalar(self.graph, &entry.module, name) {
            match found {
                Admission::Certified(value) => self.certified_scalar(value),
                Admission::Blocked(blocker) => {
                    self.scalar_gap(format!("{}:{name}", entry.module), blocker);
                }
            }
            return;
        }
        let facade = format!("{}.{name}", entry.module);
        if self.surface.scanned.contains(facade.as_str()) {
            return;
        }
        let facts = self.surface.facts;
        match facts.origin(&entry.module, name) {
            Origin::Defined(qualified, Entry::Callable(callable)) => {
                self.callable(qualified, &facade, callable);
            }
            Origin::Defined(qualified, Entry::Class(class)) => {
                self.class(qualified, &facade, class)
            }
            Origin::Defined(_, Entry::Value) | Origin::Module => {}
            Origin::Missing {
                module,
                qualified,
                blocked,
            } => self.missing(entry, name, &module, &qualified, blocked),
        }
    }

    fn certified_scalar(&mut self, _value: CertifiedScalar<'_>) {
        self.reading.certified_scalars += 1;
    }

    fn scalar_gap(&mut self, subject: String, blocker: Blocker) {
        let (cause, detail) = match blocker {
            Blocker::Route { cause, name, sites } => GapCause::blocked(&name, (cause, &sites)),
            Blocker::Scalar {
                cause,
                site,
                remedy,
            } => (GapCause::Scalar(cause), format!("{site}. {remedy}")),
        };
        self.gap(subject, cause, &detail);
    }

    /// Keep the same evidence checks before giving the reason that the route stops.
    fn missing(
        &mut self,
        entry: &PublicEntry,
        name: &str,
        module: &str,
        qualified: &str,
        blocked: Option<(RouteBlock, &[String])>,
    ) {
        let subject = format!("{}:{name}", entry.module);
        if !self.surface.scanned.contains(module) {
            return self.outside(subject, qualified);
        }
        let facade = format!("{}.{name}", entry.module);
        if self.wrapped(qualified, (&facade, &subject), GapCause::NoRecord) {
            return;
        }
        let (cause, text) = if let Some(blocked) = blocked {
            GapCause::blocked(qualified, blocked)
        } else {
            let cause = if entry.name.is_some() {
                GapCause::UnresolvedFacadeEntry
            } else {
                GapCause::NoRecord
            };
            let text = format!(
                "{qualified}: no import or definition record. Check the export name and its definition."
            );
            (cause, text)
        };
        self.gap(subject, cause, &text);
    }

    /// A covered name of a module outside the scan: a type of the standard library that the
    /// collector names counts under the premise (AD-782).
    fn outside(&mut self, subject: String, qualified: &str) {
        match standard_of(self.surface.facts, qualified) {
            None => {
                let text = "a name of a module outside the scan";
                self.gap(subject, GapCause::ExternalType, text);
            }
            Some(Standard::Changed(reason)) => {
                let text = format!("the repository may change {qualified} ({reason})");
                self.gap(subject, GapCause::ExternalType, &text);
            }
            Some(Standard::Type) if self.surface.premise => {
                BTreeSet::insert(&mut self.reading.assumed, subject);
            }
            Some(Standard::Type) => {
                let text = format!("{qualified}: a type of the standard library; {NEEDS_PREMISE}");
                self.gap(subject, GapCause::ExternalType, &text);
            }
        }
    }

    /// The form of a decorated definition that the collector models (AD-782); false when it models
    /// none. Without the premise the form is a gap that names it.
    fn wrapped(
        &mut self,
        qualified: &str,
        (facade, subject): (&str, &str),
        cause: GapCause,
    ) -> bool {
        let facts = self.surface.facts;
        let Some(found) = wrapped_of(facts, qualified) else {
            return false;
        };
        if let Wrapped::Unread(reason) = found {
            self.gap(subject.to_owned(), cause, reason);
            return true;
        }
        if matches!(found, Wrapped::Alias { .. }) {
            return true;
        }
        if !self.surface.premise {
            let text = format!("a definition with a standard decorator; {NEEDS_PREMISE}");
            self.gap(subject.to_owned(), cause, &text);
            return true;
        }
        let was = std::mem::replace(&mut self.assuming, true);
        match found {
            Wrapped::Callable {
                method,
                slots,
                returns,
                evidence,
                ..
            } => {
                let callable = Callable {
                    name: qualified.rsplit('.').next().unwrap_or(qualified).to_owned(),
                    method: *method,
                    slots: slots_of(slots),
                    returns: Some(returns.clone()),
                    evidence: evidence.clone(),
                };
                self.callable(qualified, facade, &callable);
            }
            Wrapped::Class {
                init,
                members,
                attributes,
                bases,
                evidence,
            } => {
                let class = Class {
                    kind: Some(ClassKind::Class),
                    bases: bases.clone(),
                    members: Some(members.clone()),
                    attributes: attributes.iter().cloned().collect(),
                    methods: Vec::new(),
                    evidence: evidence.clone(),
                };
                self.class(qualified, facade, &class);
                let Some(init) = init else {
                    self.assuming = was;
                    return true;
                };
                // The generated constructor: the receiver, then the parameters of the fields.
                let receiver = Slot {
                    name: "self".to_owned(),
                    kind: "positional".to_owned(),
                    shape: None,
                };
                let constructor = Callable {
                    name: "__init__".to_owned(),
                    method: Some(MethodKind::Constructor),
                    slots: std::iter::once(receiver).chain(slots_of(init)).collect(),
                    returns: Some(TypeShape::Nothing {}),
                    evidence: evidence.clone(),
                };
                let own = format!("{qualified}.__init__");
                self.callable(&own, &format!("{facade}.__init__"), &constructor);
            }
            Wrapped::Unread(_) | Wrapped::Alias { .. } => {}
        }
        self.assuming = was;
        true
    }

    fn class(&mut self, qualified: &str, facade: &str, class: &Class) {
        if !self.seen.insert(qualified.to_owned()) {
            return;
        }
        // A base that has a record is a class of the repository: its members are inherited and
        // the reading does not follow them. A base without a record is outside the scan.
        let facts = self.surface.facts;
        if let Some(base) = class.bases.iter().find(|base| facts.entry(base).is_some()) {
            self.gap(facade.to_owned(), GapCause::InheritedSurface, base);
        }
        self.members(qualified, facade, class);
        let callables = class
            .methods
            .iter()
            .filter_map(|method| match facts.entry(method) {
                Some(Entry::Callable(callable)) if method_name(&callable.name) => {
                    Some((method, callable))
                }
                _ => None,
            });
        for (method, callable) in callables {
            let named = format!("{facade}.{}", callable.name);
            self.callable(method, &named, callable);
        }
        // A member that a standard decorator replaces has no record; its form is read (AD-782).
        for member in class.members.iter().flatten().filter(|m| method_name(m)) {
            let own = format!("{qualified}.{member}");
            if facts.entry(&own).is_none() {
                let named = format!("{facade}.{member}");
                self.wrapped(&own, (&named, &named), GapCause::MemberNoRecord);
            }
        }
    }

    /// Each member that the class body binds has a record, an attribute declaration or a nested
    /// class; a class with its members withheld is one gap.
    fn members(&mut self, qualified: &str, facade: &str, class: &Class) {
        let Some(members) = &class.members else {
            let text = "the members of the class are withheld";
            return self.gap(facade.to_owned(), GapCause::MemberNoRecord, text);
        };
        for member in members.iter().filter(|member| method_name(member)) {
            let own = format!("{qualified}.{member}");
            let known = class.methods.contains(&own)
                || class.attributes.contains(member)
                || self.surface.facts.entry(&own).is_some()
                || wrapped_of(self.surface.facts, &own).is_some();
            if !known {
                let named = format!("{facade}.{member}");
                self.gap(named, GapCause::MemberNoRecord, "a member with no record");
            }
        }
    }

    fn callable(&mut self, qualified: &str, facade: &str, callable: &Callable) {
        if !self.seen.insert(qualified.to_owned()) {
            return;
        }
        let Some(returns) = &callable.returns else {
            let text = "the collector wrote no shape for this signature";
            return self.gap(facade.to_owned(), GapCause::ShapesNotWritten, text);
        };
        let receiver = callable
            .method
            .is_some_and(|kind| kind != MethodKind::Static)
            && callable
                .slots
                .first()
                .is_some_and(|slot| matches!(slot.kind.as_str(), "positional" | "positional_only"));
        self.current = qualified.to_owned();
        for slot in callable.slots.iter().skip(usize::from(receiver)) {
            self.slot(facade, &slot.name, slot.shape.as_ref(), callable);
        }
        // A constructor has no return position.
        if callable.method != Some(MethodKind::Constructor) {
            self.slot(facade, "return", Some(returns), callable);
        }
    }

    fn slot(&mut self, facade: &str, position: &str, shape: Option<&TypeShape>, owner: &Callable) {
        match shape {
            Some(shape) => self.position(facade, position, shape, owner),
            None => self.gap(
                format!("{facade}:{position}"),
                GapCause::ShapesNotWritten,
                "the collector wrote no shape for this parameter",
            ),
        }
    }

    fn position(&mut self, facade: &str, position: &str, shape: &TypeShape, owner: &Callable) {
        self.reading.positions += 1;
        let subject = format!("{facade}:{position}");
        let text = shape.text().to_owned();
        let key = format!("{}:{position}", self.current);
        let judged = judge_position(shape, &self.surface, &key);
        let (mut broad, other): (Vec<Leaf>, Vec<Leaf>) =
            judged.leaves.into_iter().partition(|leaf| leaf.broad);
        let unread = self.exceptions(facade, position, &text, &mut broad);
        let mut gaps = judged.gaps;
        if unread && !broad.is_empty() {
            gaps.push((GapCause::AllowanceNotRead, text.clone()));
            broad.clear();
        }
        let leaves: Vec<Leaf> = broad.into_iter().chain(other).collect();
        let assumed = self.assuming || judged.assumed;
        if leaves.is_empty() && gaps.is_empty() && assumed {
            BTreeSet::insert(&mut self.reading.assumed, subject.clone());
        }
        if !leaves.is_empty() {
            self.reading.violations.push(Position {
                subject,
                qualified_name: facade.to_owned(),
                position: position.to_owned(),
                text,
                leaves,
                evidence: owner.evidence.clone(),
            });
        } else if let Some((cause, written)) = gaps.into_iter().min() {
            self.gap(subject, cause, &written);
        }
    }

    /// Apply the exceptions that name this position and its exact text: one allows the one broad
    /// leaf at its `container_depth` (0 when absent); two broad leaves at one depth are ambiguous
    /// and stay. True when an exception names more than syntax reads.
    fn exceptions(
        &mut self,
        facade: &str,
        position: &str,
        text: &str,
        broad: &mut Vec<Leaf>,
    ) -> bool {
        let mut unread = false;
        for (index, item) in self.allowances.iter().enumerate() {
            let same = item.qualified_name() == facade
                && item.position() == position
                && item.annotation() == text;
            if !same {
                continue;
            }
            self.used[index] = true;
            if !exact(item) {
                unread = true;
                continue;
            }
            let depth = item
                .container_depth()
                .map_or(Some(0), |d| u32::try_from(d).ok());
            let at = broad
                .iter()
                .filter(|leaf| Some(leaf.depth) == depth)
                .count();
            if at == 1 {
                broad.retain(|leaf| Some(leaf.depth) != depth);
            }
        }
        unread
    }

    /// An exception that matches no position is stale, when no gap could hide the position.
    fn finish(&mut self) {
        if !self.reading.gaps.is_empty() {
            return;
        }
        for (index, item) in self.allowances.iter().enumerate() {
            if !self.used[index] {
                self.reading.stale.push(Stale {
                    subject: format!("{}:{}", item.qualified_name(), item.position()),
                    annotation: item.annotation().clone(),
                });
            }
        }
    }
}

/// An exception of the position, its exact text and at most a depth.
fn exact(item: &BoundaryAllowance) -> bool {
    item.field_path().is_empty()
        && item.mapping_depth().is_none()
        && item.alias_body().is_none()
        && item.key_alias_body().is_none()
        && item.literal_mapping_arm().is_none()
        && !item.native_mapping()
}
