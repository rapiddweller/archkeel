// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: an unread or mismatched runtime requirement holds the run (`proof.rs`), so only a
// requirement whose every clause the core reads can give a satisfied runtime (AD-472).

use super::*;
use crate::edges::tests::golden;
use crate::{Graph, Producer, Settings};
use archkeel_facts::envelope::{LimitSupport, Reply};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::Record;

fn checked(required: Option<&str>, version: &str) -> Runtime {
    runtime(&RuntimeFact {
        name: "collector".to_owned(),
        required: required.map(str::to_owned),
        requirement_state: RequirementState::Declared,
        version: version.to_owned(),
        target_source: None,
        target_description: None,
    })
}

#[test]
fn each_clause_of_a_read_requirement_must_hold() {
    assert_eq!(checked(Some(">=3.11"), "3.14.0"), Runtime::Satisfied);
    assert_eq!(checked(Some(">=3.9,<4.0"), "3.14.0"), Runtime::Satisfied);
    assert_eq!(
        checked(Some(" >=3.9 , <4.0 "), "3.14.0"),
        Runtime::Satisfied
    );
    assert_eq!(checked(Some(">=3.15"), "3.14.0"), Runtime::Mismatch);
    assert_eq!(checked(Some(">=3.9,<3.14"), "3.14.0"), Runtime::Mismatch);
    assert_eq!(checked(None, "3.14.0"), Runtime::Mismatch);
    // A leading zero does not change a part: `3.010` is `3.10`.
    assert_eq!(
        checked(Some(">=03.09,<3.015"), "3.14.0"),
        Runtime::Satisfied
    );
    assert_eq!(checked(Some(">=3.9,<3.010"), "3.14.0"), Runtime::Mismatch);
}

#[test]
fn a_clause_that_the_core_does_not_read_gives_an_unread_runtime() {
    for required in [
        "<=4.0",
        ">=3.9,!=3.10",
        "~=3.9",
        "==3.14",
        ">3.9",
        ">=3.9,<4.0a1",
    ] {
        assert_eq!(
            checked(Some(required), "3.14.0"),
            Runtime::Unread,
            "{required}"
        );
    }
    assert_eq!(checked(Some(">=3.9"), "3.14.0rc1"), Runtime::Unread);
}

#[test]
fn a_missing_requirement_needs_a_bound_producer_and_a_selected_target(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut reply = golden().ok_or("the golden reply")?;
    let facts = &mut reply.facts;
    facts.runtime.requirement_state = RequirementState::RequirementMissing;
    facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Supported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Unsupported,
    });
    let read = |reply: &Reply, producer: Producer| {
        let settings = Settings::new(
            "shop".into(),
            Some(reply.facts.analysis_capabilities()),
            vec![],
        )
        .with_producer(producer);
        Graph::recorded(&reply.facts, settings)
            .map(|graph| graph.observed().runtime)
            .map_err(|reason| reason.to_string())
    };
    for source in [TargetSource::Config, TargetSource::Default] {
        reply.facts.runtime.target_source = Some(source);
        assert_eq!(read(&reply, Producer::Trusted)?, Runtime::Satisfied);
        assert_eq!(read(&reply, Producer::External)?, Runtime::Unread);
    }
    let mut wrong_adapter = reply.clone();
    wrong_adapter.facts.adapter.name = "other".to_owned();
    assert_eq!(read(&wrong_adapter, Producer::Trusted)?, Runtime::Unread);

    let wire: Reply = serde_json::from_slice(&serde_json::to_vec(&reply)?)?;
    assert_eq!(
        wire.facts.runtime.target_source,
        Some(TargetSource::Default)
    );
    assert_eq!(read(&wire, Producer::Trusted)?, Runtime::Unread);
    for source in [
        None,
        Some(TargetSource::Requirement),
        Some(TargetSource::Legacy),
    ] {
        reply.facts.runtime.target_source = source;
        assert_eq!(read(&reply, Producer::Trusted)?, Runtime::Unread);
    }
    reply.facts.runtime.target_source = Some(TargetSource::Config);
    reply.facts.runtime.required = Some(">=3.99".into());
    assert_eq!(read(&reply, Producer::Trusted)?, Runtime::Unread);
    reply.facts.runtime.requirement_state = RequirementState::Declared;
    assert_eq!(read(&reply, Producer::Trusted)?, Runtime::Mismatch);
    reply.facts.runtime.requirement_state = RequirementState::MetadataMissing;
    reply.facts.runtime.required = None;
    reply.facts.runtime.version = "invalid".into();
    assert_eq!(read(&reply, Producer::Trusted)?, Runtime::Unread);
    Ok(())
}

#[test]
fn an_execution_only_pair_needs_the_marker_and_live_dispatch(
) -> Result<(), Box<dyn std::error::Error>> {
    let reply = golden().ok_or("the golden reply")?;
    for (dispatch, marker, only_execution) in [
        (false, false, false),
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        let mut facts = reply.facts.clone();
        let mut gap = GapFact::collection("unread pair", "shop.target");
        let GapFact::CollectionGap(data) = &mut gap else {
            return Err("expected a collection gap".into());
        };
        data.source_module = Some(ModuleName::new("shop.source"));
        data.dispatch = dispatch;
        data.resolution_dimension = marker.then_some(ResolutionDimension::RuntimeEffects);
        facts.coverage.gaps = vec![Record::unknown(
            FactId::new("gap"),
            "unread pair",
            None,
            "shop.source",
            gap,
        )];
        let pairs = observed(&facts, facts.analysis_capabilities(), &[Class::Pair], None).pair_gaps;
        assert_eq!(
            pairs,
            vec![crate::observed::ObservedPairGap {
                module_cycle: None,
                source: "shop.source".to_owned(),
                target: "shop.target".to_owned(),
                dispatch,
                execution: only_execution,
                no_name_route: false,
                id: "gap".to_owned(),
            }]
        );
    }
    Ok(())
}

#[test]
fn library_exports_need_support_from_every_part_of_the_profile() {
    let reply = golden().expect("golden reply");
    let source = Graph::recorded(&reply.facts, Settings::default()).expect("fixture graph");
    let mut left = source.observed().clone();
    let mut right = left.clone();
    left.standard_types = BTreeSet::from(["example:Shared", "example:Older"]);
    right.standard_types = BTreeSet::from(["example:Shared", "example:Newer"]);
    left.intersect_capabilities(&right);
    assert_eq!(left.standard_types, BTreeSet::from(["example:Shared"]));
    right.standard_types.clear();
    left.intersect_capabilities(&right);
    assert!(left.standard_types.is_empty());
}
