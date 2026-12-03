// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Orchestrate the scans of the parts of a system.

use super::{
    collect_scan, dual_run, refused, scan_contracts, Answered, Duration, Identity, PartOfRequest,
    Phases, ScanRequest, MAX_BYTES,
};

#[cfg(test)]
thread_local! {
    static PART_RULE_EXECUTIONS: std::cell::RefCell<Vec<(String, std::collections::BTreeMap<String, usize>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn take_part_rule_executions() -> Vec<(String, std::collections::BTreeMap<String, usize>)>
{
    PART_RULE_EXECUTIONS.with(|rows| std::mem::take(&mut *rows.borrow_mut()))
}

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
    for (_, part) in &prepared {
        if let Err(error) = part.collector.check_inputs() {
            return refused(request, &error.to_string()).map_err(Into::into);
        }
    }
    let mut scans = Vec::with_capacity(prepared.len());
    let (mut names_a_gap, mut timings) = (false, Phases::default());
    for (id, part) in prepared {
        #[cfg(test)]
        let before = archkeel_eval::rule_execution_counts();
        let scan = collect_scan(&part_request, Ok(part), None, Some(id), clock)?;
        #[cfg(test)]
        PART_RULE_EXECUTIONS.with(|rows| {
            let counts = archkeel_eval::rule_execution_counts()
                .into_iter()
                .filter_map(|(rule, count)| {
                    let delta = count - before.get(&rule).copied().unwrap_or(0);
                    (delta > 0).then_some((rule, delta))
                })
                .collect();
            rows.borrow_mut().push((id.to_owned(), counts));
        });
        names_a_gap |= scan.names_a_gap;
        timings = Phases::plus(timings, scan.timings);
        scans.push(scan);
    }
    let joining = clock.map(|now| now());
    let frame = dual_run::join_system(system, scans, request.html || request.topology)?;
    let html = request
        .html
        .then(|| crate::system_topology::page(system, &frame));
    Ok(Answered {
        frame,
        html,
        names_a_gap,
        timings: Some(Phases {
            join: clock
                .zip(joining)
                .map_or(Duration::ZERO, |(now, start)| now() - start),
            ..timings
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
