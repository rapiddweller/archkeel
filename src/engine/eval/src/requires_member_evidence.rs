// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Whether a profile can decide who reads the members of a type, and which contract needs it.

use archkeel_contract::{Component, DeclaredTypeKind};
use archkeel_facts::language::Language;
use archkeel_model::{Graph, Model};

/// Known wrong PASS (#3220): the TypeScript collector records no member read, so a read of a
/// restricted member stays unchecked. Only a grant with `uses` gives UNKNOWN there.
const RESTRICTED_READS_NOT_CHECKED: Language = Language::TypeScript;

/// Why the member reads of a profile are unknown. Written doors decide them from compiler facts.
pub(super) fn unread_members(model: &Model, graph: &Graph) -> Option<String> {
    if graph.written_doors().is_some() {
        return None;
    }
    let analysis = graph.observed().analysis();
    let why = if analysis.symbol_sites {
        model.profile_symbols(graph).err()?
    } else {
        "the collector does not record them; review these reads by hand".to_owned()
    };
    let language = analysis.language.display_name();
    Some(format!(
        "the member reads of the {language} code were not checked: {why}"
    ))
}

/// Why a use by `source` can exist without evidence. A re-export can hide the import of the owner.
pub(crate) fn unread_use(model: &Model, source: &Component) -> Option<String> {
    model
        .graph()
        .evidence_all()
        .into_iter()
        .filter(|graph| {
            graph.observed().analysis().language != RESTRICTED_READS_NOT_CHECKED
                && crate::profiles::component_in_evidence(model, source, graph)
        })
        .find_map(|graph| unread_members(model, graph))
}

/// True when a component of the profile can break a member restriction of another one. The reader
/// needs no grant: a value can reach it through a third component.
pub(super) fn restricts_members(model: &Model, graph: &Graph) -> bool {
    if graph.observed().analysis().language == RESTRICTED_READS_NOT_CHECKED {
        return false;
    }
    let here: Vec<_> = model
        .component_rows()
        .filter(|c| crate::profiles::component_in_evidence(model, c, graph))
        .collect();
    here.len() > 1
        && here.iter().any(|owner| {
            let label = owner.label().as_text();
            owner
                .requires()
                .iter()
                .flatten()
                .any(|grant| !grant.type_bindings().is_empty())
                || owner
                    .planned()
                    .iter()
                    .flatten()
                    .any(|item| planned_method(graph, item.as_text()))
                || model.declared_types().iter().any(|ty| {
                    ty.component == label
                        && ty.lifecycle.is_none()
                        && ty.binding.is_some()
                        && matches!(
                            ty.kind,
                            DeclaredTypeKind::Opaque | DeclaredTypeKind::Projection
                        )
                })
        })
}

/// A planned item inside a type of a scanned module (`module.Type:method`), not a module item.
fn planned_method(graph: &Graph, item: &str) -> bool {
    let owner = item.split_once(':').map_or("", |(owner, _)| owner);
    let mut inside = false;
    for (_, module) in graph.module_rows() {
        match owner.strip_prefix(module.name()) {
            Some("") => return false,
            Some(rest) => inside |= rest.starts_with('.'),
            None => {}
        }
    }
    inside
}
