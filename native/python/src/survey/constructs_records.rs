// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the construct and signal records for one module.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::{ConstructData, PlainConstructData, SignalData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::sections::SignalFact;
use archkeel_facts::vocab::{Area, EvidenceClass, Signal};
use archkeel_facts::{ConstructFact, Record};
use ruff_python_ast::Expr;
use ruff_text_size::Ranged;

use super::super::support::{Construct, Seen, Support};
use super::aliases::{Aliases, BUILTIN_CALLS};
use crate::module::{EvidenceMap, Location, Module};

pub(in crate::survey) struct Findings {
    pub records: Vec<Record<ConstructFact>>,
    pub signals: Vec<Record<SignalFact>>,
    pub support: Support,
    /// The standard Protocol checks before the caller accounts for initialization.
    pub protocol_if_declared: bool,
    /// The names that the module binds to a construct callable, for its importers: `c` in
    /// `from typing import cast as c`, `get` in `get = getattr`.
    pub exports: BTreeMap<String, BTreeSet<Construct>>,
}

pub(super) struct Records<'a> {
    pub(super) module: &'a Module,
    pub(super) evidence: &'a mut EvidenceMap,
    pub(super) owner: String,
    pub(super) support: Support,
    records: Vec<Record<ConstructFact>>,
    signals: Vec<Record<SignalFact>>,
}

impl<'a> Records<'a> {
    pub(super) fn new(module: &'a Module, evidence: &'a mut EvidenceMap) -> Self {
        Self {
            module,
            evidence,
            owner: module.name.clone(),
            support: Support::start(),
            records: Vec::new(),
            signals: Vec::new(),
        }
    }

    pub(super) fn finish(self, exports: BTreeMap<String, BTreeSet<Construct>>) -> Findings {
        Findings {
            records: self.records,
            signals: self.signals,
            support: self.support,
            protocol_if_declared: false,
            exports,
        }
    }

    /// The imports that hide a construct: `builtins`, and a star import from `typing` or `importlib`.
    pub(super) fn hide_by_import(&mut self, aliases: &Aliases) {
        if let Some(at) = aliases.builtins {
            self.hide_builtins(&at);
        }
        if let Some(at) = aliases.typing_star {
            self.hide(Construct::Cast, &at);
        }
        if let Some(at) = aliases.importlib_star {
            self.hide(Construct::DynamicImport, &at);
        }
    }

    /// Each builtin call that the survey places can hide in this module.
    pub(super) fn hide_builtins(&mut self, node: &impl Ranged) {
        for (_, construct) in BUILTIN_CALLS {
            self.hide(construct, node);
        }
    }

    /// A form that can hide a site of `construct`. The first one of each construct in a module
    /// is a record: the model reads it as a module in which the absence is not proven (#1537).
    pub(super) fn hide(&mut self, construct: Construct, node: &impl Ranged) {
        self.hide_one(construct, node);
        // A text that runs (`eval`, `exec`) can hold any construct: a declared reach of the site
        // bounds what it loads, not what it builds. A type comment is no part of such a text.
        if matches!(construct, Construct::Eval | Construct::Exec) {
            self.hide_text_contents(node);
        }
    }

    /// Each construct but a type comment, hidden by a text that runs.
    fn hide_text_contents(&mut self, node: &impl Ranged) {
        let others = Construct::PER_MODULE
            .into_iter()
            .filter(|other| *other != Construct::TypeIgnore);
        for other in others {
            self.hide_one(other, node);
        }
    }

    fn hide_one(&mut self, construct: Construct, node: &impl Ranged) {
        if Construct::PER_MODULE.contains(&construct)
            && self.support.of(construct) == Seen::Supported
        {
            let place = self.module.location(node);
            let evidence = self.module.evidence(self.evidence, node);
            self.record(
                place,
                evidence,
                &format!("unseen_form_{}", construct.word()),
                "unseen_form",
                ConstructFact::UnseenForm(PlainConstructData {
                    construct: construct.word().to_owned(),
                    // The module, not the function: an exemption of a rule names modules.
                    owner: self.module.name.clone(),
                }),
            );
        }
        self.support.downgrade(construct);
    }

    pub(super) fn call_signal(
        &mut self,
        expr: &Expr,
        func: &Expr,
        kind: &str,
        name: &str,
        signal: Signal,
        fact: fn(SignalData) -> SignalFact,
    ) {
        let mut data = self.signal_data(signal, None);
        data.expression =
            Some(self.module.text()[func.start().to_usize()..func.end().to_usize()].to_owned());
        self.signal(expr, kind, name, fact(data));
    }

    pub(super) fn getattr(&mut self, node: &impl Ranged) {
        self.signal(
            node,
            "getattr_call",
            "getattr",
            SignalFact::GetattrCall(self.signal_data(Signal::GetattrCall, None)),
        );
    }

    pub(super) fn signal_data(&self, signal: Signal, annotation: Option<&str>) -> SignalData {
        SignalData {
            annotation: annotation.map(str::to_owned),
            expression: None,
            line: None,
            owner: self.owner.clone(),
            positions: None,
            qualified_name: None,
            signal,
            statement: None,
            tag: None,
        }
    }

    pub(super) fn signal(&mut self, node: &impl Ranged, kind: &str, name: &str, data: SignalFact) {
        let place = self.module.location(node);
        let evidence = self.module.evidence(self.evidence, node);
        let id = self.site_id("TYPE", &place, kind);
        let record = self.make(id, evidence, name, Area::TypeArchitecture, data);
        self.signals.push(record);
    }

    pub(super) fn construct(
        &mut self,
        node: &impl Ranged,
        kind: &str,
        name: &str,
        fact: fn(ConstructData) -> ConstructFact,
    ) {
        let place = self.module.location(node);
        let evidence = self.module.evidence(self.evidence, node);
        self.record(place, evidence, kind, name, fact(self.data(name)));
    }

    pub(super) fn data(&self, name: &str) -> ConstructData {
        ConstructData {
            construct: name.to_owned(),
            form: None,
            handled: None,
            owner: self.owner.clone(),
        }
    }

    pub(super) fn record(
        &mut self,
        place: Location,
        evidence: String,
        kind: &str,
        name: &str,
        data: ConstructFact,
    ) {
        let id = self.site_id("CONSTRUCT", &place, kind);
        let record = self.make(id, evidence, name, Area::Constructs, data);
        self.records.push(record);
    }

    fn site_id(&self, prefix: &str, place: &Location, kind: &str) -> String {
        stable_id(
            prefix,
            &[
                Part::Text(&self.module.rel),
                Part::Number(place.line),
                Part::Number(place.column),
                Part::Text(kind),
            ],
        )
    }

    fn make<D>(&self, id: String, evidence: String, name: &str, area: Area, data: D) -> Record<D> {
        Record {
            id: FactId::new(id),
            evidence_class: EvidenceClass::Fact,
            area,
            title: format!("{} uses {name}", self.owner),
            subjects: vec![self.owner.clone()],
            evidence_ids: vec![EvidenceId::new(evidence)],
            fact_ids: Vec::new(),
            data,
        }
    }
}
