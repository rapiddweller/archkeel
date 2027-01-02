// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The publication evidence of an import.

use archkeel_facts::profile_traits::AnalysisCapabilities;
use archkeel_facts::vocab::{RouteWithheld, Visibility};
use archkeel_facts::ImportFact;

/// Publication route, outside name, and cross-crate status of an import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Published {
    pub(crate) named_type_import: bool,
    pub(crate) module_level: bool,
    pub(crate) written_binding: Option<bool>,
    pub(crate) symbol_public: Option<bool>,
    pub(crate) binding_operation: Option<bool>,
    pub(crate) written_exposure: Option<bool>,
    pub(crate) chain: Vec<String>,
    pub(crate) complete: bool,
    pub(crate) module_namespace: bool,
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
        let complete = withheld.is_none()
            && if needs_item_route_end {
                data.route_complete == Some(true) && !chain.is_empty()
            } else {
                data.route_complete != Some(false)
            };
        Self {
            named_type_import: data.named_type_import,
            module_level: data.module_level_import,
            written_binding: data.written_binding,
            symbol_public: crate::symbols::nullable(&data.symbol_visibility).map(|v| match v {
                Visibility::Private => false,
                Visibility::PublicName => true,
            }),
            binding_operation: data.binding_operation,
            written_exposure: data.written_exposure,
            chain,
            complete,
            module_namespace: analysis.import_call_names_namespace
                && matches!(fact, ImportFact::DynamicImport(_)),
            outside: data.published_as.clone(),
            other_crate: data.other_crate == Some(true),
            withheld,
            hops: data.route_withheld_hops.clone().unwrap_or_default(),
        }
    }

    /// A complete route with no name: the import of a declared reach.
    pub(crate) fn complete(other_crate: bool) -> Self {
        Self {
            complete: true,
            other_crate,
            ..Self::default()
        }
    }
}
