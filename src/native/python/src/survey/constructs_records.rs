// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the construct and signal records for one module.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::{ConstructData, PlainConstructData, SignalData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::sections::SignalFact;
use archkeel_facts::vocab::{Area, Signal};
use archkeel_facts::{ConstructFact, Record};
use ruff_python_ast::Expr;
use ruff_text_size::Ranged;

use super::super::support::{Construct, Seen, Support};
use super::aliases::Aliases;
use crate::module::{EvidenceMap, Location, Module};

pub(in crate::survey) struct Findings {
    pub records: Vec<Record<ConstructFact>>,
    pub signals: Vec<Record<SignalFact>>,
    pub support: Support,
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
    comparisons: BTreeMap<String, usize>,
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
            comparisons: BTreeMap::new(),
            signals: Vec::new(),
        }
    }

    pub(super) fn finish(self, exports: BTreeMap<String, BTreeSet<Construct>>) -> Findings {
        Findings {
            records: self.records,
            signals: self.signals,
            support: self.support,
            exports,
        }
    }

    /// Star imports that do not identify their written bindings.
    pub(super) fn hide_by_import(&mut self, aliases: &Aliases) {
        if let Some(at) = aliases.typing_star {
            self.hide(Construct::Cast, &at);
        }
        if let Some(at) = aliases.importlib_star {
            self.hide(Construct::DynamicImport, &at);
        }
        if let Some(at) = aliases.operator_star {
            self.hide(Construct::StringLiteralCompare, &at);
        }
    }

    /// A form that can hide a site of `construct`. The first one of each construct in a module
    /// is a record: the model reads it as a module in which the absence is not proven (#1537).
    pub(super) fn hide(&mut self, construct: Construct, node: &impl Ranged) {
        if Construct::PER_MODULE.contains(&construct)
            && self.support.of(construct) == Seen::Supported
        {
            self.record(
                node,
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

    pub(super) fn call_data(&self, func: &Expr, signal: Signal) -> SignalData {
        let mut data = self.signal_data(signal, None);
        data.expression =
            Some(self.module.text()[func.start().to_usize()..func.end().to_usize()].to_owned());
        data
    }

    pub(super) fn assertion(&mut self, stmt: &impl Ranged) {
        self.record(
            stmt,
            "assert_statement",
            "assert",
            ConstructFact::AssertStatement(PlainConstructData {
                construct: "assert".to_owned(),
                owner: self.owner.clone(),
            }),
        );
    }

    pub(super) fn exception(&mut self, handler: &impl Ranged, broad: bool) {
        if broad {
            let name = Construct::BroadExcept.word();
            self.record(
                handler,
                name,
                name,
                ConstructFact::BroadExcept(self.data(name)),
            );
        } else {
            self.hide(Construct::BroadExcept, handler);
        }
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

    pub(super) fn dunder_dict(&mut self, node: &impl Ranged) {
        let name = Construct::DunderDict.word();
        self.record(
            node,
            name,
            name,
            ConstructFact::DunderDict(PlainConstructData {
                construct: name.to_owned(),
                owner: self.owner.clone(),
            }),
        );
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
        node: &impl Ranged,
        kind: &str,
        name: &str,
        data: ConstructFact,
    ) {
        let place = self.module.location(node);
        let evidence = self.module.evidence(self.evidence, node);
        let id = self.site_id("CONSTRUCT", &place, kind);
        // A branch, comparison and call can start at one site but end on different lines.
        if matches!(data, ConstructFact::StringLiteralCompare(_)) {
            let index = self
                .comparisons
                .entry(id.clone())
                .or_insert(self.records.len());
            if let Some(record) = self.records.get_mut(*index) {
                record.evidence_ids.push(EvidenceId::new(evidence));
                record.evidence_ids.sort_unstable();
                record.evidence_ids.dedup();
                return;
            }
        }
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
        Record::fact(
            FactId::new(id),
            area,
            format!("{} uses {name}", self.owner),
            vec![self.owner.clone()],
            vec![EvidenceId::new(evidence)],
            data,
        )
    }
}
