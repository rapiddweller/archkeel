// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run of the scan entry: one scan of each part, joined into one frame. A child of `scan`:
//! the entry owns the request and the single-part scan; this file owns the join of the parts.

use super::*;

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
    let html = request.html.then(|| archkeel_report::page(&frame));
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
