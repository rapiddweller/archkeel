// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The observed sites and contract relations used by direction and interface rules.

use archkeel_contract::{Component, DeclaredTypeKind, EntityKind};
use archkeel_facts::door::UnresolvedCause;

use archkeel_model::{in_scope, Import, Model, SignatureRelation};

/// One import between two components and its relation to a grant or public entry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Crossing<'m> {
    /// The import that crosses.
    pub(crate) import: &'m Import,
    /// The component of the importing module.
    pub(crate) source: &'m Component,
    /// The component of the imported module.
    pub(crate) target: &'m Component,
    /// Whether a contract entry covers the site. `None` means the binding evidence
    /// does not establish that relation.
    pub(crate) permission: Option<bool>,
    /// The missing compiler evidence for a written site.
    pub(crate) written_cause: Option<UnresolvedCause>,
    /// True when produced from compiler `written_doors` (whose unresolved holds are reported
    /// per site by `Source::WrittenDoors`, not as a duplicate syntax-import `Cause::Undecided`).
    pub(crate) from_written_doors: bool,
}

/// A name that a re-export publishes outside its package (AD-608).
pub(crate) struct Publication<'m> {
    /// The re-export record.
    pub(crate) import: &'m Import,
    /// The component that publishes the name.
    pub(crate) component: &'m Component,
    /// The published name, `*` for an unresolved glob.
    pub(crate) name: &'m str,
    /// The name or its whole module appears in `public`.
    pub(crate) listed: bool,
    /// The record states one name, rather than an unresolved glob.
    pub(crate) name_known: bool,
}

/// An absent or empty `public` list publishes nothing (AD-2260 rule 4).
pub(crate) fn publishes_nothing(component: &Component) -> bool {
    component.public().iter().flatten().next().is_none()
}

/// The names a provider explicitly lists at a module.
pub(crate) fn published_names<'a>(
    provider: &'a Component,
    module: &'a str,
) -> impl Iterator<Item = &'a str> {
    provider.public().iter().flatten().filter_map(move |entry| {
        let (at, name) = entry.as_text().split_once(':')?;
        (at == module).then_some(name)
    })
}

/// Decide whether the provider publishes the path with the given binding evidence.
pub(crate) fn published_path(
    provider: &Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> bool {
    ((name.is_none() || exposed)
        && provider
            .public()
            .iter()
            .flatten()
            .any(|entry| entry.as_text() == module))
        || published_names(provider, module)
            .any(|published| name == Some(published) || prefix && name.is_none())
}

pub(crate) fn has_grants(source: &Component) -> bool {
    source
        .requires()
        .iter()
        .flatten()
        .any(|entry| entry.effective_selectors().next().is_some() || !entry.uses().is_empty())
}

/// Whether a requirement covers a known import or a possible edge without a proven symbol.
pub(crate) fn grant_covers(
    model: &Model,
    source: &Component,
    target: &Component,
    binding_operation: Option<bool>,
    mut assess: impl FnMut(&str) -> Option<bool>,
) -> Option<bool> {
    let grants = source
        .requires()
        .iter()
        .flatten()
        .filter(|entry| entry.component() == target.label());
    any_covered(grants.map(|grant| {
        let through = grant
            .through()
            .iter()
            .map(|port| match_kind(model, grant, port.as_text(), assess(port.as_text())));
        let permission = any_covered(through);
        if permission == Some(true) {
            return permission;
        }
        any_covered(
            std::iter::once(permission).chain(
                grant
                    .type_bindings()
                    .iter()
                    .map(|port| type_match(model, target, port, assess(port), binding_operation)),
            ),
        )
    }))
}

pub(crate) fn any_covered(permissions: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut undecided = false;
    for permission in permissions {
        match permission {
            Some(true) => return Some(true),
            Some(false) => {}
            None => undecided = true,
        }
    }
    (!undecided).then_some(false)
}

fn match_kind(
    model: &Model,
    grant: &archkeel_contract::Requirement,
    port: &str,
    path: Option<bool>,
) -> Option<bool> {
    if path != Some(true)
        || !grant
            .constant_bindings()
            .iter()
            .any(|binding| binding == port)
    {
        return path;
    }
    constant_binding(model, port)
}

fn type_match(
    model: &Model,
    target: &Component,
    port: &str,
    path: Option<bool>,
    binding_operation: Option<bool>,
) -> Option<bool> {
    if path == Some(true)
        && model.declared_types().iter().any(|spec| {
            spec.component == target.label().as_text()
                && spec.kind == DeclaredTypeKind::Alias
                && spec.binding.as_deref() == Some(port)
        })
    {
        let proven = binding_kind(
            &model.related_declaration(Some(port)),
            EntityKind::TypeAlias,
        )?;
        return if proven {
            binding_operation.map(|used| !used)
        } else {
            Some(false)
        };
    }
    path
}

pub(crate) fn constant_binding(model: &Model, port: &str) -> Option<bool> {
    binding_kind(&model.related_declaration(Some(port)), EntityKind::Constant)
}

pub(crate) fn binding_kind(relation: &SignatureRelation<'_>, expected: EntityKind) -> Option<bool> {
    match relation {
        SignatureRelation::Matched(entity) => match entity.kind {
            kind if kind == expected => Some(true),
            EntityKind::Binding | EntityKind::Symbol => None,
            _ => Some(false),
        },
        // The Python collector omits ambiguous assignments from the symbol table.
        SignatureRelation::NoObserved {
            complete_coverage: true,
            ..
        } if expected == EntityKind::Constant => Some(false),
        _ => None,
    }
}

/// `_required_port_assessment`: a module prefix, or an exact `module:symbol` port.
pub(crate) fn port_matches(
    port: &str,
    module: &str,
    symbol: Option<&str>,
    known: bool,
) -> Option<bool> {
    let Some((port_module, port_symbol)) = port.split_once(':') else {
        return Some(in_scope(module, port));
    };
    if module != port_module {
        Some(false)
    } else {
        known.then_some(symbol == Some(port_symbol))
    }
}

pub(crate) fn permits_written(
    model: &Model,
    caller: &Component,
    provider: &Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> Option<bool> {
    if published_path(provider, module, name, false, exposed) {
        return grant_covers(model, caller, provider, None, |port| {
            if prefix && name.is_none() && port.contains(':') {
                return Some(port.split_once(':').is_some_and(|(at, _)| at == module));
            }
            if name.is_some() && !exposed && !port.contains(':') {
                return Some(false);
            }
            port_matches(port, module, name, true)
        });
    }
    // At a prefix, the publication and the grant must name the same path.
    if prefix && name.is_none() {
        any_covered(published_names(provider, module).map(|published| {
            grant_covers(model, caller, provider, None, |port| {
                port_matches(port, module, Some(published), true)
            })
        }))
    } else {
        Some(false)
    }
}

pub(crate) fn selector_match<'a>(
    through: impl IntoIterator<Item = &'a archkeel_contract::Selector>,
    granted_operations: &[String],
    type_bindings: &[String],
    mut assess: impl FnMut(&str) -> Option<bool>,
) -> Option<Option<String>> {
    if let Some((idx, sel)) = through
        .into_iter()
        .enumerate()
        .find(|(_, s)| assess(s.as_text()) == Some(true))
    {
        return Some(
            granted_operations
                .get(idx)
                .cloned()
                .or_else(|| Some(sel.as_text().to_owned())),
        );
    }
    type_bindings
        .iter()
        .find(|tb| assess(tb) == Some(true))
        .map(|tb| Some(tb.clone()))
}

pub(crate) fn find_req_match(
    model: &Model,
    source: &Component,
    target: &Component,
    binding_operation: Option<bool>,
    mut assess: impl FnMut(&str) -> Option<bool>,
) -> Option<(Option<String>, bool)> {
    source
        .requires()
        .iter()
        .flatten()
        .filter(|entry| entry.component() == target.label())
        .find_map(|req| {
            selector_match(req.through(), req.granted_operations(), &[], |port| {
                match_kind(model, req, port, assess(port))
            })
            .or_else(|| {
                req.type_bindings()
                    .iter()
                    .find(|port| {
                        type_match(model, target, port, assess(port), binding_operation)
                            == Some(true)
                    })
                    .map(|port| Some(port.clone()))
            })
            .map(|op| (op, !req.uses().is_empty()))
        })
}

pub(crate) fn grant_declaration(source: &Component, target: &Component) -> String {
    format!(
        "component:{}#requires.{}",
        source.label().as_text(),
        target.label().as_text()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use archkeel_contract::testing::{node, tree};
    use archkeel_facts::envelope::Profile;
    use archkeel_model::{Graph, Settings};
    use serde_json::json;

    #[test]
    fn empty_grant_selectors_permit_nothing() {
        // Direct core-contract v2 form with empty `through` and `type_bindings` must not grant.
        let mut caller_node = node("caller");
        caller_node["requires"] = json!([{
            "component": "provider",
            "rationale": "Empty selector negative control.",
            "through": []
        }]);
        let mut provider_node = node("provider");
        provider_node["modules"] = json!(["app.provider"]);
        let built = tree(&[
            ("", node("sys")),
            ("app/caller", caller_node),
            ("app/provider", provider_node),
        ])
        .expect("tree");
        let reply = crate::evidence_scope_tests::base_reply(
            Profile::Python,
            "app",
            &[(
                "FILE-provider",
                "app/provider/__init__.py",
                "app.provider",
                "app",
            )],
        );
        let ingested = archkeel_store::ingest_typed(reply).expect("reply");
        let settings = Settings::new(
            "app".to_owned(),
            Profile::Python.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["app".to_owned()]);
        let graph = Graph::derive_for(&ingested, settings, &Default::default(), Default::default())
            .expect("graph");
        let model = Model::of_directories(built.comparison(), graph, None).expect("model");
        let contract = model.contract();
        let caller = contract
            .components()
            .iter()
            .find(|c| c.label().as_text() == "caller")
            .expect("caller");
        let provider = contract
            .components()
            .iter()
            .find(|c| c.label().as_text() == "provider")
            .expect("provider");
        assert!(!has_grants(caller));
        assert_eq!(
            grant_covers(&model, caller, provider, None, |_| Some(true)),
            Some(false)
        );
        assert_eq!(
            permits_written(
                &model,
                caller,
                provider,
                "app.provider",
                Some("fn_a"),
                false,
                true,
            ),
            Some(false)
        );
    }
}
