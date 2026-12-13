// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Bind each measured HTTP request to the unique compiler declaration of its caller.

use archkeel_facts::envelope::{Evidence, HttpGet};
use archkeel_facts::{Record, SymbolFact};
use serde::Serialize;

use crate::records::Place;

#[derive(Serialize)]
pub(crate) struct Observation {
    pub(crate) caller: String,
    pub(crate) call: Place,
    pub(crate) import: Place,
    pub(crate) url: Option<String>,
}

pub(crate) fn record(
    observations: &[Observation],
    module: &str,
    symbols: &[Record<SymbolFact>],
    evidence: &mut Vec<Evidence>,
    requests: &mut Vec<HttpGet>,
) {
    for site in observations {
        let mut matches = symbols.iter().filter(|row| {
            matches!(row.payload(), SymbolFact::Function(data)
            if data.parent.is_none() && data.source_binding_unique == Some(true)
            && data.module.as_str() == module && data.name == site.caller)
        });
        let (Some(row), None) = (matches.next(), matches.next()) else {
            continue;
        };
        let call = site.call.evidence();
        let import = site.import.evidence();
        requests.push(HttpGet {
            source: row.fact_id().clone(),
            call: call.id.clone(),
            import: import.id.clone(),
            url: site.url.clone(),
        });
        evidence.extend([call, import]);
    }
}
