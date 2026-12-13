// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Project the exact observed binding and authoritative contract declaration reference for a
//! `ViolationDetail` published in `verification.findings`.

use archkeel_eval::Violation;

/// Return `(observed_binding, contract_declaration)` derived strictly from `violation` and resolved
/// component IDs, keeping `refs` acyclic with `violation_detail`.
pub(super) fn of(
    violation: &Violation,
    source_component: Option<&str>,
    target_component: Option<&str>,
) -> (Option<String>, Option<String>) {
    let src_id = |fallback: &str| source_component.unwrap_or(fallback).to_owned();
    let dst_id = |fallback: &str| target_component.unwrap_or(fallback).to_owned();
    let rule_ref = || Some(format!("rule:{}", violation.rule()));
    match violation {
        Violation::SignatureMismatch(sig) => (
            sig.binding.clone(),
            Some(format!(
                "component:{}#provides.{}",
                dst_id(&sig.component),
                sig.operation
            )),
        ),
        Violation::Unrequired {
            cited,
            cause,
            symbol,
            source_component,
            target_component,
            ..
        } => (
            Some(binding_of(cited.target_module(), symbol.as_deref())),
            cause.has_grant().then(|| {
                format!(
                    "component:{}#requires.{}",
                    src_id(source_component),
                    dst_id(target_component)
                )
            }),
        ),
        Violation::PrivateImport {
            cited,
            symbol,
            target_component,
            target_has_public,
            ..
        } => (
            Some(binding_of(cited.target_module(), symbol.as_deref())),
            if *target_has_public {
                Some(format!("component:{}#provides", dst_id(target_component)))
            } else {
                rule_ref()
            },
        ),
        Violation::Publication(found) => (
            Some(format!("{}:{}", found.cited.source_module(), found.name)),
            Some(format!("component:{}#provides", src_id(&found.component))),
        ),
        Violation::UnusedPublic(item) => {
            (Some(format!("{}:{}", item.module, item.name)), rule_ref())
        }
        Violation::Forbidden { cited, symbol, .. } => (
            Some(binding_of(cited.target_module(), symbol.as_deref())),
            rule_ref(),
        ),
        Violation::OutsideScope { cited, .. }
        | Violation::Undeclared { cited, .. }
        | Violation::Peer { cited, .. } => (Some(cited.target_module().to_owned()), rule_ref()),
        Violation::Unassigned { name, .. } => (Some(name.clone()), rule_ref()),
        Violation::NotAllowedChild { child, .. } => (Some(child.clone()), rule_ref()),
        Violation::OuterLayer(layer) => (
            None,
            Some(format!(
                "component:{}#requires.{}",
                src_id(&layer.source_component),
                dst_id(&layer.target_component)
            )),
        ),
        Violation::FileSize(_) | Violation::Cycle(_) | Violation::Construct(_) => {
            (None, rule_ref())
        }
    }
}

fn binding_of(module: &str, symbol: Option<&str>) -> String {
    symbol.map_or_else(|| module.to_owned(), |name| format!("{module}:{name}"))
}
