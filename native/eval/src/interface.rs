// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Import violations of the public interface (AD-428) and publications outside it (AD-608).

use crate::violation::Violation;
use archkeel_contract::InterfaceBoundary;
use archkeel_model::Model;

pub(crate) fn check(id: &str, rule: &InterfaceBoundary, model: &Model) -> Vec<Violation> {
    let mut rows: Vec<_> = crate::provider_door::interface_crossings(model, rule)
        .into_iter()
        .filter(|c| c.permission == Some(false))
        .map(|c| {
            Violation::private_import(
                id,
                [c.source.label().as_text(), c.target.label().as_text()],
                c.import,
            )
        })
        .collect();
    // AD-608: a name that a re-export publishes outside its package and `public` does not list.
    rows.extend(
        crate::provider_door::interface_publications(model, rule)
            .into_iter()
            .filter(|p| p.name_known && !p.listed)
            .map(|p| Violation::publication(id, p.component.label().as_text(), p.name, p.import)),
    );
    rows.sort_by(|a, b| a.id().cmp(b.id()));
    rows
}
