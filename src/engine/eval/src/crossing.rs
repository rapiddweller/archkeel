// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The observed sites and contract relations used by direction and interface rules.

use archkeel_contract::{Component, DeclaredTypeKind, EntityKind, Requirement};
use archkeel_facts::door::UnresolvedCause;

use crate::requires::requires_aliases::ReexportAliases;
use archkeel_model::{in_scope, owner_of, Import, InterfaceGap, Model, SignatureRelation};

/// Keep the grant that proved a written crossing. A later search can pick an unrelated port.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Permission<'a> {
    Granted(&'a Component, &'a str, &'a Requirement),
    GrantedMember(&'a Component, &'a str, &'a str, &'a str),
    Checked(Option<bool>),
    UnprovenRoute,
    MissingMember(&'static str),
    DeniedMember(&'a Component, &'a str, &'a str),
}

impl<'a> Permission<'a> {
    pub(crate) fn verdict(self) -> Option<bool> {
        match self {
            Self::Granted(..) | Self::GrantedMember(..) => Some(true),
            Self::Checked(verdict) => verdict,
            Self::MissingMember(_) | Self::UnprovenRoute => None,
            Self::DeniedMember(..) => Some(false),
        }
    }

    pub(crate) fn first(items: impl IntoIterator<Item = Self>) -> Self {
        let mut result = Self::Checked(Some(false));
        for item in items {
            match item.verdict() {
                Some(true) => return item,
                None => result = item,
                Some(false) => {}
            }
        }
        result
    }
}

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
    pub(crate) permission: Permission<'m>,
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

/// `facade_covers`: one hop of a route against the public entries of the target component.
pub(super) fn covers_port(
    model: &Model,
    target: &Component,
    module: &str,
    name: &str,
) -> Result<bool, InterfaceGap> {
    if name.starts_with('_') {
        return Ok(false);
    }
    if published_path(target, module, Some(name), false, false) {
        return Ok(true);
    }
    if !published_path(target, module, None, false, false) {
        return Ok(false);
    }
    let file = model
        .graph()
        .module_rows()
        .find(|(_, m)| m.name() == module)
        .map(|(_, m)| m);
    file.map(|m| {
        m.exports().is_empty() && !m.exports_literal() || m.exports().iter().any(|n| n == name)
    })
    .ok_or(InterfaceGap::PublicationSurface)
}

#[derive(Clone, Copy)]
pub(crate) enum PortQuery<'a> {
    Import(&'a str, Option<&'a str>, bool),
    Facade(&'a str),
    Prefix(&'a str),
    Hidden(&'a str, &'a str),
    Alias(&'a ReexportAliases, &'a str),
}

impl PortQuery<'_> {
    fn matches(&self, model: &Model, target: &Component, port: &str) -> Option<bool> {
        match *self {
            Self::Import(module, symbol, known) => port_matches(port, module, symbol, known),
            Self::Facade(module) => Some(in_scope(
                module,
                port.split_once(':').map_or(port, |(m, _)| m),
            )),
            Self::Prefix(module) => Some(
                port.split_once(':')
                    .map_or_else(|| in_scope(module, port), |(m, _)| m == module),
            ),
            Self::Hidden(module, name) => Some(port.split_once(':') == Some((module, name))),
            Self::Alias(aliases, qualified) => {
                let (module, name) = port.split_once(':')?;
                if owner_of(model, module).and_then(|id| model.component_by_id(id)) != Some(target)
                    || covers_port(model, target, module, name) != Ok(true)
                {
                    return Some(false);
                }
                aliases.equivalent(&port.replacen(':', ".", 1), qualified)
            }
        }
    }
}

/// Preserve declaration order. Both the verdict and the audit stop at the first proven grant.
fn grant_checks<'a, 'q>(
    model: &'a Model,
    source: &'a Component,
    target: &'a Component,
    binding_operation: Option<bool>,
    query: PortQuery<'q>,
) -> impl Iterator<Item = (Option<bool>, &'a str, &'a Requirement)> + use<'a, 'q> {
    source
        .requires()
        .iter()
        .flatten()
        .filter(move |entry| entry.component() == target.label())
        .flat_map(move |req| {
            let through = req
                .through()
                .iter()
                .enumerate()
                .map(move |(index, selector)| {
                    let port = selector.as_text();
                    let path = query.matches(model, target, port);
                    let operation = req
                        .granted_operations()
                        .get(index)
                        .map_or(port, String::as_str);
                    (match_kind(model, req, port, path), operation, req)
                });
            through.chain(req.type_bindings().iter().map(move |port| {
                let path = query.matches(model, target, port);
                (
                    type_match(model, target, port, path, binding_operation),
                    port.as_str(),
                    req,
                )
            }))
        })
}

pub(crate) fn grant_covers(
    model: &Model,
    source: &Component,
    target: &Component,
    binding_operation: Option<bool>,
    query: PortQuery<'_>,
) -> Option<bool> {
    any_covered(
        grant_checks(model, source, target, binding_operation, query)
            .map(|(permission, _, _)| permission),
    )
}

pub(crate) fn find_req_match(
    model: &Model,
    source: &Component,
    target: &Component,
    binding_operation: Option<bool>,
    query: PortQuery<'_>,
) -> Option<(Option<String>, bool)> {
    grant_checks(model, source, target, binding_operation, query)
        .find(|(permission, _, _)| *permission == Some(true))
        .map(|(_, operation, req)| (Some(operation.to_owned()), !req.uses().is_empty()))
}

pub(crate) fn any_covered(permissions: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    Permission::first(permissions.into_iter().map(Permission::Checked)).verdict()
}

fn match_kind(model: &Model, grant: &Requirement, port: &str, path: Option<bool>) -> Option<bool> {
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
fn port_matches(port: &str, module: &str, symbol: Option<&str>, known: bool) -> Option<bool> {
    let Some((port_module, port_symbol)) = port.split_once(':') else {
        return Some(in_scope(module, port));
    };
    if module != port_module {
        Some(false)
    } else {
        known.then_some(symbol == Some(port_symbol))
    }
}

pub(crate) fn permits_written<'a>(
    model: &'a Model,
    caller: &'a Component,
    provider: &'a Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> Permission<'a> {
    let check = |query| {
        Permission::first(grant_checks(model, caller, provider, None, query).map(
            |(permission, operation, req)| match permission {
                Some(true) => Permission::Granted(provider, operation, req),
                _ => Permission::Checked(permission),
            },
        ))
    };
    if published_path(provider, module, name, false, exposed) {
        let query = match name {
            None if prefix => PortQuery::Prefix(module),
            Some(name) if !exposed => PortQuery::Hidden(module, name),
            _ => PortQuery::Import(module, name, true),
        };
        return check(query);
    }
    // At a prefix, the publication and the grant must name the same path.
    if prefix && name.is_none() {
        Permission::first(
            published_names(provider, module)
                .map(|published| check(PortQuery::Import(module, Some(published), true))),
        )
    } else {
        Permission::Checked(Some(false))
    }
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
    fn a_proven_grant_stops_the_search_even_after_an_unknown() {
        let mut items = [None, Some(false), Some(true), Some(false)].into_iter();
        assert_eq!(any_covered(items.by_ref()), Some(true));
        assert_eq!(items.next(), Some(Some(false)));
        assert_eq!(any_covered([None, Some(false)]), None);
    }

    fn grant_model(through: &[&str]) -> Model {
        let mut caller_node = node("caller");
        caller_node["requires"] = json!([{
            "component": "provider",
            "rationale": "Use the selected operations.",
            "through": through
        }]);
        let mut provider_node = node("provider");
        provider_node["modules"] = json!(["app.provider"]);
        provider_node["provides"] = json!([{"id":"api","operations":[
            {"name":"first", "binding":"app.provider:a"},
            {"name":"second", "binding":"app.provider:b"}
        ]}]);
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
        let ingested = archkeel_admission::ingest_typed(reply).expect("reply");
        let settings = Settings::new(
            "app".to_owned(),
            Profile::Python.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["app".to_owned()]);
        let graph = Graph::derive_for(&ingested, settings, &Default::default(), Default::default())
            .expect("graph");
        Model::of_directories(built.comparison(), graph, None).expect("model")
    }

    #[test]
    fn only_a_proven_port_supplies_an_audit_operation() {
        let model = grant_model(&["api.first", "api.second"]);
        let component = |name| {
            model
                .component_by_id(model.component(name).unwrap())
                .unwrap()
        };
        let caller = component("caller");
        let provider = component("provider");
        let module = "app.provider";
        for (query, expected, operation) in [
            (PortQuery::Import(module, None, false), None, None),
            (
                PortQuery::Import(module, Some("c"), true),
                Some(false),
                None,
            ),
            (
                PortQuery::Hidden(module, "b"),
                Some(true),
                Some("api.second"),
            ),
            (PortQuery::Prefix(module), Some(true), Some("api.first")),
            (PortQuery::Prefix("app"), Some(false), None),
        ] {
            assert_eq!(
                grant_covers(&model, caller, provider, None, query),
                expected
            );
            assert_eq!(
                find_req_match(&model, caller, provider, None, query),
                operation.map(|op| (Some(op.to_owned()), false))
            );
        }
    }

    #[test]
    fn empty_grant_selectors_permit_nothing() {
        let model = grant_model(&[]);
        let caller = model
            .component_by_id(model.component("caller").unwrap())
            .unwrap();
        let provider = model
            .component_by_id(model.component("provider").unwrap())
            .unwrap();
        assert!(!has_grants(caller));
        assert_eq!(
            grant_covers(
                &model,
                caller,
                provider,
                None,
                PortQuery::Prefix("app.provider")
            ),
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
            )
            .verdict(),
            Some(false)
        );
    }
}
