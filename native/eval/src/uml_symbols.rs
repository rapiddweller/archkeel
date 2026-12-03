// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide the symbol entities and relationships of the UML target (AD-512).

use archkeel_contract::{Entity, EntityKind, PresenceKind, Relationship, RelationshipKind};
use archkeel_contract::{ResolutionKind, Target};
use archkeel_model::{SymbolEntity, UmlFacts};

use crate::uml::{entity, word, Assessed, UmlDiff};

const BASES: &[RelationshipKind] = &[
    RelationshipKind::Inherits,
    RelationshipKind::Realizes,
    RelationshipKind::MixesIn,
];

pub(super) fn assess(facts: &UmlFacts<'_>, target: &Target, wanted: &Entity) -> Vec<Assessed> {
    let found = match facts.matching(wanted) {
        Ok(found) => found,
        Err(cause) => return vec![Assessed::Unknown(cause)],
    };
    if *wanted.presence() == PresenceKind::Referenced {
        return match found.as_slice() {
            [actual] => crate::uml_details::details(wanted, actual),
            _ => unknown("referenced endpoint without one definition"),
        };
    }
    let actual = match found.as_slice() {
        [] => return vec![Assessed::Absent(facts.absent(wanted.qualified_name()))],
        [actual] => *actual,
        _ => return unknown("several definitions share a declared name"),
    };
    if actual.conditional {
        return unknown("definition under control flow");
    }
    if actual.kind == EntityKind::Binding && actual.kind != *wanted.kind() {
        return unknown("binding does not establish the entity kind");
    }
    if actual.kind != *wanted.kind() {
        return vec![Assessed::Fail(UmlDiff {
            subject: wanted.id().as_text().to_owned(),
            fact: format!("{} is a {}", actual.name, word(&actual.kind)),
            cause: "recorded entity kind differs",
            evidence: actual.evidence.clone(),
        })];
    }
    let mut result = vec![Assessed::Pass];
    result.extend(containment(facts, target, wanted, actual));
    result.extend(crate::uml_details::details(wanted, actual));
    result
}

fn unknown(cause: &str) -> Vec<Assessed> {
    vec![Assessed::Unknown(cause.to_owned())]
}

fn containment(
    facts: &UmlFacts<'_>,
    target: &Target,
    wanted: &Entity,
    actual: &SymbolEntity,
) -> Vec<Assessed> {
    let parent = wanted
        .parent_id()
        .as_ref()
        .and_then(|id| entity(target, id.as_text()));
    let Some(parent) = parent else {
        return Vec::new();
    };
    match parent.kind() {
        EntityKind::Component => return Vec::new(),
        EntityKind::Package if *wanted.kind() != EntityKind::Module => return Vec::new(),
        _ => {}
    }
    let found = facts.matching(parent).unwrap_or_default();
    let ([owner], Some(recorded)) = (found.as_slice(), actual.parent.as_deref()) else {
        return unknown("lexical parent cannot be identified");
    };
    if owner.id == recorded {
        return vec![Assessed::Pass];
    }
    vec![Assessed::Fail(UmlDiff {
        subject: wanted.id().as_text().to_owned(),
        fact: format!("{} lies in {recorded}", actual.name),
        cause: "lexical parent differs",
        evidence: actual.evidence.clone(),
    })]
}

pub(super) fn relationship(facts: &UmlFacts<'_>, target: &Target, edge: &Relationship) -> Assessed {
    let kind = *edge.kind();
    if let Err(cause) = facts.sites() {
        return Assessed::Unknown(cause);
    }
    let end = |id: &str| entity(target, id).map(|item| facts.matching(item));
    let source = end(edge.source_id().as_text());
    let found = edge.target_id().as_ref().and_then(|id| end(id.as_text()));
    let (Some(Ok(sources)), Some(Ok(targets))) = (source, found) else {
        return Assessed::Unknown("relationship endpoint cannot be identified".to_owned());
    };
    let ([from], [to]) = (sources.as_slice(), targets.as_slice()) else {
        return Assessed::Unknown(
            "relationship endpoints cannot be identified uniquely".to_owned(),
        );
    };
    if from.conditional || to.conditional {
        return Assessed::Unknown("relationship endpoint under control flow".to_owned());
    }
    let Ok(table) = facts.symbols() else {
        return Assessed::Unknown("relationship endpoint without symbol facts".to_owned());
    };
    let sites: Vec<_> = table
        .edges()
        .iter()
        .filter(|site| site.kind == kind && site.source == from.id)
        .collect();
    let matched = sites.iter().any(|site| {
        site.resolution == ResolutionKind::Resolved && site.target.as_deref() == Some(&to.id)
    });
    if matched {
        return Assessed::Pass;
    }
    if sites.iter().any(|site| {
        site.resolution != ResolutionKind::Resolved
            && site.resolution != ResolutionKind::NotApplicable
    }) {
        return Assessed::Unknown(format!("unresolved {} site", word(&kind)));
    }
    let complete = facts.written_complete();
    if kind == RelationshipKind::Calls
        && complete
        && sites
            .iter()
            .any(|site| site.resolution == ResolutionKind::NotApplicable)
    {
        let evidence = sites
            .iter()
            .filter(|site| site.resolution == ResolutionKind::NotApplicable)
            .flat_map(|site| site.evidence.clone())
            .collect();
        return Assessed::Fail(UmlDiff {
            subject: edge.id().as_text().to_owned(),
            fact: format!("{} -> {}", from.name, to.name),
            cause: "declared call is absent",
            evidence,
        });
    }
    if BASES.contains(&kind) && complete && table.bases_complete(&from.id) {
        return Assessed::Fail(UmlDiff {
            subject: edge.id().as_text().to_owned(),
            fact: format!("{} -> {}", from.name, to.name),
            cause: "declared base is absent",
            evidence: from.evidence.clone(),
        });
    }
    Assessed::Unknown(format!("{} inventory is not complete", word(&kind)))
}
