// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The phase timings of a scan request (#659): asked for, they leave the frame as it is, and they
// are positive times that sum to no more than the time of the scan in the core.

use std::cell::Cell;
use std::time::Duration;

use super::*;

#[test]
fn a_scan_gives_its_phases_only_when_asked_and_the_frame_does_not_change() {
    let root = repository("timings");
    import_only(&root);
    let mut asked = request(&root);
    let plain = answer(asked.to_string().as_bytes()).unwrap();
    assert!(!plain.timings_asked);
    asked["timings"] = serde_json::json!(true);
    let timed = answer(asked.to_string().as_bytes()).unwrap();
    assert_eq!(timed.frame, plain.frame);
    assert!(timed.timings_asked);
    let phases = timed.timings.expect("the scan was measured");
    let parts = [
        phases.prepare,
        phases.collect,
        phases.validate,
        phases.evaluate,
        phases.render,
    ];
    assert!(parts.iter().all(|time| *time > Duration::ZERO));
    assert_eq!(phases.join, Duration::ZERO);
    assert!(parts.iter().sum::<Duration>() <= phases.wall);
}

#[test]
fn a_scan_without_timings_does_not_read_the_clock() {
    let root = repository("no-clock");
    import_only(&root);
    let input = request(&root).to_string();
    let calls = Cell::new(0);
    let now = || {
        calls.set(calls.get() + 1);
        Duration::from_millis(calls.get())
    };
    let answer = match operation(input.as_bytes(), &now).unwrap() {
        ScanResult::Measured(answer) => Some(*answer),
        ScanResult::Contract(_) | ScanResult::Edit(_) => None,
    }
    .expect("expected a measurement result");
    assert!(!answer.timings_asked);
    assert_eq!(calls.get(), 0);
}

#[test]
fn a_refused_scan_has_no_phases_but_the_request_still_asked() {
    let root = repository("timings-refused");
    let mut asked = request(&root);
    asked["config"] = serde_json::json!("missing.toml");
    asked["timings"] = serde_json::json!(true);
    let refused = answer(asked.to_string().as_bytes()).unwrap();
    assert!(refused.names_a_gap && refused.timings_asked && refused.timings.is_none());
}

fn system_request(root: &Path, timings: bool) -> serde_json::Value {
    let mut asked = request(root);
    asked["system"] = serde_json::json!(true);
    asked["config"] = serde_json::json!("alpha/src/a/archkeel.toml");
    if timings {
        asked["timings"] = serde_json::json!(true);
    }
    asked
}

fn measure_with_clock(input: &[u8], now: &impl Fn() -> Duration) -> Answered {
    match operation(input, now).unwrap() {
        ScanResult::Measured(answer) => Some(*answer),
        ScanResult::Contract(_) | ScanResult::Edit(_) => None,
    }
    .expect("expected a measurement result")
}

fn sum_phases(phases: &Phases) -> Duration {
    phases.prepare
        + phases.collect
        + phases.validate
        + phases.evaluate
        + phases.render
        + phases.join
}

fn assert_protocol_line(phases: &Phases) {
    let line = phases.line();
    let doc: Value = serde_json::from_str(&line).expect("timings line must be valid JSON");
    let top = doc.as_object().expect("timings line must be a JSON object");
    assert_eq!(top.len(), 6, "{line}");
    assert_eq!(doc["protocol"], "archkeel-core-timings-1");
    assert_eq!(doc["clock"], "monotonic");
    assert_eq!(doc["unit"], "seconds");
    let core_seconds = doc["core_seconds"]
        .as_f64()
        .expect("core_seconds must be a number");
    assert!(core_seconds.is_finite() && core_seconds >= 0.0, "{line}");
    let map = doc["phases"]
        .as_object()
        .expect("phases must be a JSON object");
    let keys: Vec<&str> = map.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["prepare", "collect", "validate", "evaluate", "render", "join"]
    );
    let mut total = 0.0;
    for key in keys {
        let value = map[key].as_f64().expect("phase must be a number");
        assert!(value.is_finite() && value >= 0.0, "{key}: {line}");
        total += value;
    }
    let breakdown = doc["prepare_breakdown"]
        .as_object()
        .expect("prepare_breakdown must be a JSON object");
    let breakdown_keys: Vec<&str> = breakdown.keys().map(String::as_str).collect();
    assert_eq!(breakdown_keys, ["repository", "producer"]);
    let repo = breakdown["repository"]
        .as_f64()
        .expect("prepare_breakdown.repository must be a number");
    let producer = breakdown["producer"]
        .as_f64()
        .expect("prepare_breakdown.producer must be a number");
    assert!(repo.is_finite() && repo >= 0.0, "{line}");
    assert!(producer.is_finite() && producer >= 0.0, "{line}");
    let prepare = map["prepare"].as_f64().expect("prepare must be a number");
    assert!(
        repo + producer <= prepare + 1e-5,
        "prepare_breakdown sum {} exceeded prepare {prepare}: {line}",
        repo + producer
    );
    assert!(
        total <= core_seconds + 1e-5,
        "phases sum {total} exceeded core_seconds {core_seconds}: {line}"
    );
}

#[test]
fn a_system_run_aggregates_all_parts_and_join_without_double_counting() {
    let root = fixture_repository("timings-system", "U-two-parts");
    let plain_req = system_request(&root, false);
    let timed_req = system_request(&root, true);

    let plain = answer(plain_req.to_string().as_bytes()).unwrap();
    assert!(!plain.timings_asked);
    assert!(plain.timings.is_some());

    let timed = answer(timed_req.to_string().as_bytes()).unwrap();
    assert_eq!(timed.frame, plain.frame);
    assert!(timed.timings_asked);
    let phases = timed.timings.expect("system run was measured");
    assert!(sum_phases(&phases) <= phases.wall);
    assert_protocol_line(&phases);

    // Deterministic monotonic stepping clock proves every executed phase is measured with zero
    // double counting across both parts and join (`join_parts` + `Graph::join`).
    let ticks = Cell::new(0_u64);
    let stepping = || {
        let next = ticks.get() + 1;
        ticks.set(next);
        Duration::from_millis(next)
    };
    let stepped = measure_with_clock(timed_req.to_string().as_bytes(), &stepping);
    assert_eq!(stepped.frame, plain.frame);
    assert!(stepped.timings_asked);
    let stepped_phases = stepped.timings.expect("stepped system run was measured");
    assert!(sum_phases(&stepped_phases) <= stepped_phases.wall);
    // Two parts collected (1 tick each) and validated (store+check + python::bound per part),
    // plus both `join_parts` and `Graph::join` (2 ticks), plus prepare, evaluate, and render.
    assert!(stepped_phases.prepare > Duration::ZERO);
    assert_eq!(stepped_phases.collect, Duration::from_millis(2));
    assert_eq!(stepped_phases.validate, Duration::from_millis(4));
    assert_eq!(stepped_phases.join, Duration::from_millis(2));
    assert!(stepped_phases.evaluate > Duration::ZERO);
    assert_eq!(stepped_phases.render, Duration::from_millis(1));
    assert_protocol_line(&stepped_phases);
}

#[test]
fn a_single_part_scan_keeps_join_at_zero_under_stepping_clock() {
    let root = repository("timings-single-step");
    import_only(&root);
    let mut asked = request(&root);
    asked["timings"] = serde_json::json!(true);
    let ticks = Cell::new(0_u64);
    let stepping = || {
        let next = ticks.get() + 1;
        ticks.set(next);
        Duration::from_millis(next)
    };
    let stepped = measure_with_clock(asked.to_string().as_bytes(), &stepping);
    let phases = stepped.timings.expect("single-part scan was measured");
    assert_eq!(phases.join, Duration::ZERO);
    assert!(sum_phases(&phases) <= phases.wall);
    assert_protocol_line(&phases);
}

#[test]
fn a_system_run_without_timings_does_not_read_the_clock() {
    let root = fixture_repository("timings-system-no-clock", "U-two-parts");
    let input = system_request(&root, false).to_string();
    let calls = Cell::new(0_u64);
    let now = || {
        calls.set(calls.get() + 1);
        Duration::from_millis(calls.get())
    };
    let answered = measure_with_clock(input.as_bytes(), &now);
    assert!(!answered.timings_asked);
    assert_eq!(calls.get(), 0);
}

#[test]
fn a_refused_system_run_has_no_phases_but_still_marks_timings_asked() {
    let root = fixture_repository("timings-system-refused", "U-two-parts");
    fs::write(
        root.join("beta/src/b/archkeel.toml"),
        "[scan]\nroots_typo = []\n",
    )
    .unwrap();
    let asked = system_request(&root, true);
    let refused = answer(asked.to_string().as_bytes()).unwrap();
    assert!(refused.names_a_gap);
    assert!(refused.timings_asked);
    assert!(refused.timings.is_none());
}

#[test]
fn prepare_timings_distinguish_producer_prepare_from_repo_and_contract_prepare() {
    let root = fixture_repository("timings-producer-split", "U-two-parts");
    let timed_req = system_request(&root, true);
    let ticks = Cell::new(0_u64);
    let stepping = || {
        let next = ticks.get() + 1;
        ticks.set(next);
        Duration::from_millis(next)
    };
    let stepped = measure_with_clock(timed_req.to_string().as_bytes(), &stepping);
    let phases = stepped.timings.expect("stepped system run was measured");
    let (repo_prepare, producer_prepare) = phases.prepare_breakdown();
    // 2 parts => 2 ticks of producer preparation, separated from repo/contract preparation,
    // summing cleanly to `phases.prepare` with zero double counting.
    assert_eq!(producer_prepare, Duration::from_millis(2));
    assert!(repo_prepare > Duration::ZERO);
    assert_eq!(repo_prepare + producer_prepare, phases.prepare);
    assert!(sum_phases(&phases) <= phases.wall);
    assert_protocol_line(&phases);
    let doc: Value = serde_json::from_str(&phases.line()).unwrap();
    assert_eq!(doc["prepare_breakdown"]["producer"], 0.002);
    assert_eq!(
        doc["prepare_breakdown"]["repository"].as_f64().unwrap(),
        repo_prepare.as_secs_f64()
    );

    // Synthetic `Phases` that sets only `prepare` falls back cleanly to `(prepare, 0)`.
    let synthetic = Phases {
        prepare: Duration::from_millis(5),
        ..Phases::default()
    };
    assert_eq!(
        synthetic.prepare_breakdown(),
        (Duration::from_millis(5), Duration::ZERO)
    );
}
