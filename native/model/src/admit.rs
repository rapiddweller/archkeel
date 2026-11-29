// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Admit exact scalar exports from observed definitions, import bindings and residual effects.

use archkeel_facts::envelope::{ScalarBinding, ScalarCandidate, ScalarObstacle};

use crate::boundary_facts::{BoundaryFacts, RouteBlock};
use crate::causes::ScalarBlockCause;
use crate::graph::Graph;

const HOP_LIMIT: usize = 8;

/// An exact scalar candidate with a complete proof for this route.
pub(crate) struct CertifiedScalar<'a> {
    _definition: &'a ScalarCandidate,
}

impl<'a> CertifiedScalar<'a> {
    fn new(definition: &'a ScalarCandidate) -> Self {
        Self {
            _definition: definition,
        }
    }
}

/// The result of checking a scalar export candidate.
pub(crate) enum Admission<'a> {
    Certified(CertifiedScalar<'a>),
    Blocked(Blocker),
}

/// The first condition of the scalar proof that the facts do not establish.
pub(crate) enum Blocker {
    Route {
        cause: RouteBlock,
        name: String,
        sites: Vec<String>,
    },
    Scalar {
        cause: ScalarBlockCause,
        site: String,
        remedy: &'static str,
    },
}

impl Blocker {
    fn scalar(cause: ScalarBlockCause, site: &str) -> Self {
        Self::Scalar {
            cause,
            site: site.to_owned(),
            remedy: ScalarBlockCause::remedy(cause),
        }
    }
}

/// Try the closed scalar proof for a public re-export. `None` means no candidate is reached.
pub(crate) fn admit_scalar<'a>(
    graph: &'a Graph,
    module: &str,
    name: &str,
) -> Option<Admission<'a>> {
    let facts = graph.boundary()?;
    let mut route = vec![(module, name)];
    let mut sites = &[][..];
    let mut blocker = None;
    for _ in 0..HOP_LIMIT {
        let &(module, name) = route.last()?;
        let (hop, evidence) = facts.scalar_hop(module, name)?;
        let proof = hop.blocked.or_else(|| {
            evidence
                .is_empty()
                .then_some(RouteBlock::SourceBindingNotUnique)
        });
        if let Some(cause) = proof {
            blocker.get_or_insert_with(|| Blocker::Route {
                cause,
                name: format!("{module}.{name}"),
                sites: evidence.to_vec(),
            });
        } else if !hop.local {
            blocker.get_or_insert_with(|| {
                let at = evidence.first().map_or(module, String::as_str);
                Blocker::scalar(ScalarBlockCause::ImportTarget, at)
            });
        }
        route.push((&hop.module, &hop.symbol));
        sites = evidence;
        if let Some(definition) = facts.scalar_candidate(&hop.module, &hop.symbol) {
            return Some(match blocker {
                Some(blocked) => Admission::Blocked(blocked),
                None => certify(graph, facts, &route, definition),
            });
        }
    }
    let &(module, name) = route.last()?;
    facts.scalar_hop(module, name)?;
    Some(Admission::Blocked(blocker.unwrap_or_else(|| {
        Blocker::Route {
            cause: RouteBlock::HopLimit,
            name: format!("{module}.{name}"),
            sites: sites.to_vec(),
        }
    })))
}

fn certify<'a>(
    graph: &Graph,
    facts: &BoundaryFacts,
    route: &[(&str, &str)],
    definition: &'a ScalarCandidate,
) -> Admission<'a> {
    if let Err(blocked) = sole_definition(definition) {
        return Admission::Blocked(blocked);
    }
    if let Some(blocked) = route_obstacle(graph, facts, route, &definition.site) {
        return Admission::Blocked(blocked);
    }
    Admission::Certified(CertifiedScalar::new(definition))
}

fn sole_definition(candidate: &ScalarCandidate) -> Result<(), Blocker> {
    match candidate.binding {
        Some(ScalarBinding::Sole)
            if !candidate.site.is_empty() && !candidate.literal.is_empty() =>
        {
            Ok(())
        }
        Some(ScalarBinding::NotSole) => Err(Blocker::Route {
            cause: RouteBlock::SourceBindingNotUnique,
            name: format!("{}.{}", candidate.module, candidate.name),
            sites: vec![candidate.site.clone()],
        }),
        _ => Err(Blocker::scalar(
            ScalarBlockCause::MissingBinding,
            &candidate.site,
        )),
    }
}

fn route_obstacle(
    graph: &Graph,
    facts: &BoundaryFacts,
    route: &[(&str, &str)],
    definition_site: &str,
) -> Option<Blocker> {
    for &(module, name) in route {
        if let Some(site) = facts.scalar_module_getattr(module) {
            return Some(Blocker::scalar(ScalarBlockCause::ModuleGetattr, site));
        }
        if graph.has_child_module(module, name) {
            return Some(Blocker::scalar(
                ScalarBlockCause::ChildModule,
                definition_site,
            ));
        }
    }
    let obstacles = facts.scalar_obstacles()?;
    if let Some((kind, site)) = obstacles
        .iter()
        .find(|(kind, _)| *kind != ScalarObstacle::OpaqueCode)
    {
        let cause = match kind {
            ScalarObstacle::AttributeWrite => ScalarBlockCause::AttributeWrite,
            ScalarObstacle::NamespaceWrite => ScalarBlockCause::NamespaceWrite,
            ScalarObstacle::OpaqueCode => ScalarBlockCause::OpaqueCode,
        };
        return Some(Blocker::scalar(cause, site));
    }
    let modules: Vec<_> = route.iter().map(|(module, _)| *module).collect();
    if let Some(id) = graph.scalar_effect(&modules) {
        let site = facts.scalar_gap_site(id).unwrap_or(id);
        return Some(Blocker::scalar(ScalarBlockCause::ResidualEffect, site));
    }
    obstacles
        .first()
        .map(|(_, site)| Blocker::scalar(ScalarBlockCause::OpaqueCode, site))
}

#[cfg(test)]
mod tests {
    use super::*;
    use archkeel_facts::envelope::ScalarKind;

    #[test]
    fn candidate_without_binding_evidence_is_blocked() {
        let candidate = ScalarCandidate {
            module: "app.model".to_owned(),
            name: "VALUE".to_owned(),
            kind: ScalarKind::String,
            literal: "'value'".to_owned(),
            site: "app/model.py:1".to_owned(),
            binding: None,
        };
        assert!(matches!(
            sole_definition(&candidate),
            Err(Blocker::Scalar { cause: ScalarBlockCause::MissingBinding, site, .. })
                if site == candidate.site
        ));
    }
}
