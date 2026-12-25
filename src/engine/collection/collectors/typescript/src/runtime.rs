// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Admit runtime observations from the TypeScript compiler into native facts.

use archkeel_facts::data::{GapEffect, OperationAnchor, RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::{GapFact, Record};
use serde::Serialize;

use crate::http_get::Observation;
use crate::records::Place;

#[derive(Default, Serialize)]
pub(crate) struct Runtime {
    pub(crate) effects: Vec<Effect>,
    pub(crate) http_gets: Vec<Observation>,
}

#[derive(Serialize)]
pub(crate) struct Operation {
    pub(crate) place: Place,
    pub(crate) expression: String,
    pub(crate) items: Vec<(String, String)>,
    pub(crate) start: u32,
    pub(crate) end: u32,
}

impl Operation {
    pub(crate) fn site(&self, path: &str, module: &str) -> Option<RuntimeSite> {
        if self.start >= self.end {
            return None;
        }
        let expression = self.expression.trim();
        let item = serde_json::to_string(&self.items).ok()?;
        let anchor = OperationAnchor::of(&item, expression)?;
        RuntimeSite::exact(path, module, anchor, expression)
    }
}

#[derive(Serialize)]
pub(crate) struct Effect {
    pub(crate) kind: Kind,
    pub(crate) operation: Operation,
    pub(crate) exact: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Write,
    Dynamic,
    Export,
    Unresolved,
    UnresolvedDispatch,
    GlobalRead,
    /// A browser member outside the closed table, by its name.
    PageMember(&'static str),
}

pub(crate) fn record_effects(
    effects: &[Effect],
    module: &str,
    evidence: &mut Vec<Evidence>,
    gaps: &mut Vec<Record<GapFact>>,
) {
    for effect in effects {
        let at = &effect.operation.place;
        let row = at.evidence();
        let held;
        let reason = match effect.kind {
            Kind::Write => "Global write in a scanned module",
            Kind::Dynamic => "Unbounded runtime operation in a scanned module",
            Kind::Export => "Runtime export value is not bounded",
            Kind::Unresolved | Kind::UnresolvedDispatch | Kind::GlobalRead => {
                "global access not decided"
            }
            Kind::PageMember(name) => {
                held = page_member_reason(name);
                &held
            }
        };
        let site = || {
            effect
                .exact
                .then(|| effect.operation.site(&at.file, module))
                .flatten()
        };
        let mut gap = match effect.kind {
            Kind::Unresolved => GapFact::resolution(reason, module),
            Kind::GlobalRead => global_read_gap(reason, module, site()),
            _ => runtime_gap(reason, module, site()),
        };
        if let (Kind::PageMember(name), GapFact::SourceResolutionGap(data)) =
            (effect.kind, &mut gap)
        {
            data.browser_member = Some(name.to_owned());
        }
        gaps.push(Record::unknown_gap(reason, Some(row.id.as_str()), module, gap).1);
        evidence.push(row);
    }
}

pub(crate) fn page_member_reason(name: &str) -> String {
    format!("Browser member outside the allowed members: {name}")
}

/// A read of a global object holds the rules that read it. It does not hide a package import.
fn global_read_gap(reason: &str, module: &str, site: Option<RuntimeSite>) -> GapFact {
    let mut gap = GapFact::resolution(reason, module);
    if let GapFact::SourceResolutionGap(data) = &mut gap {
        data.effect = Some(GapEffect::GlobalRead);
        data.runtime_hazard = site.is_some();
        data.runtime_site_kind = site.as_ref().map(|_| RuntimeSiteKind::TypescriptRuntime);
        data.runtime_site = site;
    }
    gap
}

pub(crate) fn runtime_gap(reason: &str, module: &str, site: Option<RuntimeSite>) -> GapFact {
    let mut gap = GapFact::resolution(reason, module);
    if let GapFact::SourceResolutionGap(data) = &mut gap {
        data.effect = Some(GapEffect::EveryModule);
        data.runtime_hazard = site.is_some();
        data.window_inventory_incomplete = site.is_none();
        data.runtime_site_kind = site.as_ref().map(|_| RuntimeSiteKind::TypescriptRuntime);
        data.runtime_site = site;
    }
    gap
}
