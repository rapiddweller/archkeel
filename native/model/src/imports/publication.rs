// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The publication evidence of an import.

use archkeel_facts::profile_traits::AnalysisCapabilities;
use archkeel_facts::vocab::RouteWithheld;
use archkeel_facts::ImportFact;

/// What a record states about publication: the route of its name (AD-504, AD-604), the name
/// that it publishes outside the package of its module (AD-608), and whether it receives a
/// publication of another crate of the workspace (AD-622).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Published {
    pub(crate) written_binding: Option<bool>,
    pub(crate) written_exposure: Option<bool>,
    pub(crate) chain: Vec<String>,
    pub(crate) complete: bool,
    pub(crate) module_namespace: bool,
    pub(crate) needs_item_route_end: bool,
    pub(crate) outside: Option<String>,
    pub(crate) other_crate: bool,
    pub(crate) withheld: Option<(RouteWithheld, Option<String>)>,
    pub(crate) hops: Vec<String>,
}

impl Published {
    pub(super) fn of(fact: &ImportFact, analysis: AnalysisCapabilities) -> Self {
        let data = fact.data();
        let needs_item_route_end = analysis.explicit_item_route_end
            && data.symbol.as_deref().is_some_and(|name| name != "*");
        let chain = data.reexport_chain.clone().unwrap_or_default();
        let withheld = data.withheld();
        let complete = if needs_item_route_end {
            data.route_complete == Some(true) && !chain.is_empty() && withheld.is_none()
        } else {
            data.route_complete != Some(false)
        };
        Self {
            written_binding: data.written_binding,
            written_exposure: data.written_exposure,
            chain,
            complete,
            module_namespace: analysis.import_call_names_namespace
                && matches!(fact, ImportFact::DynamicImport(_)),
            needs_item_route_end,
            outside: data.published_as.clone(),
            other_crate: data.other_crate == Some(true),
            withheld,
            hops: data.route_withheld_hops.clone().unwrap_or_default(),
        }
    }

    /// A complete route with no name: the import of a declared reach.
    pub(crate) fn complete() -> Self {
        Self {
            complete: true,
            ..Self::default()
        }
    }
}
