// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Orchestrate the scans of the parts of a system.

use super::{
    collect_scan, dual_run, refused, scan_contracts, Answered, Duration, Identity, PartOfRequest,
    Phases, ScanRequest, MAX_BYTES,
};

pub(super) fn system_run(
    request: &ScanRequest,
    identity: &Identity<'_>,
    system: &archkeel_collect::System,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, crate::refusal::Error> {
    if request.baseline.is_some() || request.write_baseline {
        let reason = "collect: unsupported: a system run has no baseline";
        return refused(request, reason).map_err(Into::into);
    }
    let part_request = ScanRequest {
        html: false,
        part_of: None,
        topology: request.topology || request.html,
        ..request.clone()
    };
    let mut prepared = Vec::with_capacity(system.parts.len());
    for part in &system.parts {
        let part_identity = Identity {
            config: &part.config,
            ..*identity
        };
        let part_scan = scan_contracts::preflight(
            &part_identity,
            MAX_BYTES,
            request.root_only,
            request.explorer,
            clock,
        )?;
        match part_scan {
            Ok(ready) => prepared.push((&part.id, ready)),
            Err(error) => return refused(request, &error.to_string()).map_err(Into::into),
        }
    }
    let (mut frames, mut verifications) = (Vec::new(), Vec::new());
    let (mut names_a_gap, mut timings) = (false, Some(Phases::default()));
    for (id, part) in prepared {
        let answered = collect_scan(&part_request, Ok(part), None, Some(id), clock)?;
        let dual_run::RunOutcome::Completed(verification) = answered.outcome else {
            return Ok(answered);
        };
        names_a_gap |= answered.names_a_gap;
        timings = timings
            .zip(answered.timings)
            .map(|(sum, part)| Phases::plus(sum, part));
        frames.push(answered.frame);
        verifications.push(*verification);
    }
    let joining = clock.map(|now| now());
    let (frame, verification) = crate::system::join(
        system,
        &frames,
        &mut verifications,
        request.html || request.topology,
    )?;
    let html = request
        .html
        .then(|| crate::system_topology::page(system, &frame));
    Ok(Answered {
        frame,
        outcome: dual_run::RunOutcome::Completed(Box::new(verification)),
        html,
        names_a_gap,
        timings: timings.map(|sum| Phases {
            join: clock
                .zip(joining)
                .map_or(Duration::ZERO, |(now, start)| now() - start),
            ..sum
        }),
        timings_asked: false,
    })
}

/// Read the report links for a part without adding them to the published frame.
pub(super) fn part_of(
    asked: &PartOfRequest,
    identity: &Identity<'_>,
) -> Result<dual_run::PartOf, String> {
    let document = Identity {
        config: &asked.document,
        ..*identity
    };
    let refused = |why: &str| format!("collect: unsupported: --part-of {}: {why}", asked.document);
    let system = match archkeel_collect::read_system(&document) {
        Ok(Some(system)) => system,
        Ok(None) => {
            return Err(refused(
                "not a system document (a .json file of kind system)",
            ))
        }
        Err(refusal) => return Err(refused(&refusal.reason)),
    };
    let part = system
        .parts
        .iter()
        .find(|part| part.config == identity.config)
        .ok_or_else(|| {
            refused(&format!(
                "no part names the configuration {}; name the system document of this part",
                identity.config
            ))
        })?;
    Ok(dual_run::PartOf {
        system: system.title.clone(),
        part: part.title.clone(),
        href: asked.href.clone(),
    })
}
