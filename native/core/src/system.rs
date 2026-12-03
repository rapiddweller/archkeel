// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The frame of a system run (AD-616): one scan for each part of a system document, joined into
//! one frame. The rows of each part stay as they are; a rule id that two parts use refuses the run.
//! Eval supplies the system verdict and the verdict of each part. The part
//! `system` names each part with its profile, which the Language view of the report reads.

use std::collections::BTreeMap;

use archkeel_collect::{System, SystemPart};
use archkeel_eval::Conformity;
use serde_json::{json, Map, Value};

use crate::dual_run::{InterfaceProvenance, InterfaceRow, PartRow, SystemFrame, Verification};

/// Join the documents of the parts before the request writes a frame.
pub(crate) fn join(
    system: &System,
    frames: &[Map<String, Value>],
    verifications: &mut [Verification],
    topology: bool,
) -> Result<(Map<String, Value>, Verification), String> {
    if frames.len() != system.parts.len() || verifications.len() != frames.len() {
        return Err("system: each part must have exactly one verification".to_owned());
    }
    let first = frames.first().ok_or("system: no part")?;
    let mut frame = Map::new();
    for key in ["engine", "protocol"] {
        frame.insert(
            key.to_owned(),
            first.get(key).cloned().unwrap_or(Value::Null),
        );
    }
    join_explorer(system, frames, &mut frame);
    let outcome = archkeel_eval::decide_system(verifications.iter().map(|verification| {
        (
            Some(verification.status),
            Some(verification.scope.as_ref().copied()),
        )
    }));
    let status = outcome.status;
    frame.insert("status".to_owned(), json!(status));
    let rationales = disjoint(frames, "rule_rationales")?;
    if !rationales.is_empty() {
        frame.insert("rule_rationales".to_owned(), Value::Object(rationales));
    }
    let file_sizes = disjoint(frames, "file_sizes")?;
    if !file_sizes.is_empty() {
        frame.insert("file_sizes".to_owned(), Value::Object(file_sizes));
    }
    frame.insert("locations".to_owned(), Value::Object(locations(frames)?));
    frame.insert("sections".to_owned(), Value::Object(sections(frames)));
    // A part that names its whole contract in one text makes it the text of the system (the
    // first such part, as for the refused collect): its gap row is then the only one (AD-546).
    let whole = frames.iter().find(|part| whole_contract(part).is_some());
    let gaps = match whole {
        Some(part) => list(part, "gaps").collect(),
        None => frames.iter().flat_map(|part| list(part, "gaps")).collect(),
    };
    frame.insert("gaps".to_owned(), Value::Array(gaps));
    let rows = frames.iter().flat_map(|part| list(part, "collection_gaps"));
    frame.insert("collection_gaps".to_owned(), Value::Array(rows.collect()));
    let excluded: Vec<Value> = frames
        .iter()
        .flat_map(|part| list(part, "excluded_sources"))
        .collect();
    if !excluded.is_empty() {
        frame.insert("excluded_sources".to_owned(), Value::Array(excluded));
    }
    let scope = outcome
        .scope
        .ok_or("system: the verification scope is missing")?
        .map_err(String::clone);
    if !matches!(outcome.scope, Some(Err(_))) {
        check_explanations(system, frames, verifications)?;
    }
    let open = scope.as_ref().err().map(String::as_str);
    frame.insert("scope".to_owned(), json!(open.unwrap_or(COMPLETE)));
    if let Some(premise) = premise(frames) {
        frame.insert("premise".to_owned(), json!(premise));
    }
    frame.insert("measures".to_owned(), Value::Null);
    let digest = archkeel_facts::identity::sha256_hex(&system.document.1);
    frame.insert("contract_digest".to_owned(), json!(digest));
    frame.insert("self_test".to_owned(), self_test(system, frames, &digest));
    frame.insert("unsupported".to_owned(), unsupported(frames));
    let rows = system
        .parts
        .iter()
        .zip(frames)
        .zip(outcome.parts)
        .zip(verifications.iter());
    let parts = rows
        .map(|(((part, found), status), verification)| row(part, found, status, verification))
        .collect();
    let described = describe(system, &digest, scope.is_ok(), parts);
    if topology {
        let sources: Vec<_> = system.parts.iter().zip(frames).collect();
        if let Some(found) = crate::system_topology::topology(&sources, open)? {
            frame.insert("topology".to_owned(), found);
        }
        if let Some(found) = crate::system_topology::explain(frames) {
            frame.insert("explain".to_owned(), found);
        }
    }
    let described = serde_json::to_value(described).map_err(|error| error.to_string())?;
    frame.insert("system".to_owned(), described);
    let coverage = verifications
        .iter()
        .flat_map(|part| part.coverage.iter().cloned())
        .collect();
    frame.extend(join_rules(verifications)?);
    Ok((
        frame,
        Verification {
            status,
            scope,
            coverage,
            rule_rows: Default::default(),
        },
    ))
}

fn describe(
    system: &System,
    digest: &str,
    scope_complete: bool,
    parts: Vec<PartRow<Conformity>>,
) -> SystemFrame<Conformity> {
    SystemFrame {
        title: system.title.clone(),
        document: system.document.0.clone(),
        scope_complete: Some(scope_complete),
        parts,
        interfaces: system
            .interfaces
            .iter()
            .map(|i| InterfaceRow {
                id: i.id.clone(),
                source: i.source.clone(),
                target: i.target.clone(),
                title: i.title.clone(),
                schema: i.schema.clone(),
                provenance: InterfaceProvenance::Declared {
                    document: system.document.0.clone(),
                    contract_digest: digest.to_owned(),
                    declaration_id: i.id.clone(),
                },
            })
            .collect(),
    }
}

fn join_rules(verifications: &mut [Verification]) -> Result<Map<String, Value>, String> {
    let mut rule_rows = archkeel_report::RulePublication::default();
    for verification in verifications {
        rule_rows.add_part(std::mem::take(&mut verification.rule_rows))?;
    }
    match serde_json::to_value(rule_rows).map_err(|error| error.to_string())? {
        Value::Object(published) => Ok(published),
        _ => Err("system: published rule rows are not an object".to_owned()),
    }
}

fn join_explorer(system: &System, frames: &[Map<String, Value>], frame: &mut Map<String, Value>) {
    let explorer: Vec<_> = system
        .parts
        .iter()
        .zip(frames)
        .flat_map(|(part, frame)| {
            list(frame, "explorer").map(|mut rows| {
                rows["part"] = json!(part.id);
                rows
            })
        })
        .collect();
    if !explorer.is_empty() {
        frame.insert("explorer".to_owned(), Value::Array(explorer));
    }
}

fn map<'a>(
    part: &'a Map<String, Value>,
    key: &str,
) -> impl Iterator<Item = (&'a String, &'a Value)> {
    part.get(key)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
}

fn list<'a>(part: &'a Map<String, Value>, key: &str) -> impl Iterator<Item = Value> + 'a {
    part.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .cloned()
}

/// The map `key` of all parts: a rule id names one rule of one part.
fn disjoint(frames: &[Map<String, Value>], key: &str) -> Result<Map<String, Value>, String> {
    let mut joined = Map::new();
    for (name, value) in frames.iter().flat_map(|part| map(part, key)) {
        if joined.insert(name.clone(), value.clone()).is_some() {
            return Err(format!("system: two parts name the rule {name} ({key})"));
        }
    }
    Ok(joined)
}

/// The locations of all parts. An evidence id is a digest of its place, so one id names one place.
fn locations(frames: &[Map<String, Value>]) -> Result<Map<String, Value>, String> {
    let mut joined = Map::new();
    for (id, place) in frames.iter().flat_map(|part| map(part, "locations")) {
        match joined.insert(id.clone(), place.clone()) {
            Some(other) if other != *place => {
                return Err(format!("system: the evidence {id} names two places"))
            }
            _ => {}
        }
    }
    Ok(joined)
}

/// The rows of each section, of all parts.
fn sections(frames: &[Map<String, Value>]) -> Map<String, Value> {
    let mut joined: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (name, rows) in frames.iter().flat_map(|part| map(part, "sections")) {
        let rows = rows.as_array().into_iter().flatten().cloned();
        joined.entry(name.clone()).or_default().extend(rows);
    }
    joined
        .into_iter()
        .map(|(name, rows)| (name, Value::Array(rows)))
        .collect()
}

/// The assumptions that the collectors of the parts state (AD-540), each once in the order of the
/// parts: a part whose proofs rest on a premise keeps it in the system frame.
fn premise(frames: &[Map<String, Value>]) -> Option<String> {
    let mut found: Vec<&str> = Vec::new();
    for text in frames
        .iter()
        .filter_map(|part| part.get("premise")?.as_str())
    {
        if !found.contains(&text) {
            found.push(text);
        }
    }
    let (_, prefixes) = found.split_last_mut()?;
    for text in prefixes {
        *text = text.trim_end_matches('.');
    }
    Some(found.join("; "))
}

const COMPLETE: &str = "complete";

/// The first explaining row of a part frame: an UNKNOWN rule (by rule id), a rule without a
/// decision, or a gap. A part that is UNKNOWN has one, or the frame is unsound.
fn has_explanation(part: &Map<String, Value>) -> bool {
    map(part, "explained").any(|(_, why)| why.is_string())
        || part
            .get("unsupported")
            .and_then(|value| value.get("rules"))
            .is_some_and(|rules| match rules {
                Value::Object(rules) => rules.values().any(Value::is_string),
                other => other.is_string(),
            })
        || ["gaps", "collection_gaps"]
            .into_iter()
            .flat_map(|key| list(part, key))
            .any(|gap| gap.get("reason").is_some_and(Value::is_string))
}

fn check_explanations(
    system: &System,
    frames: &[Map<String, Value>],
    verifications: &[Verification],
) -> Result<(), String> {
    for ((part, frame), verification) in system.parts.iter().zip(frames).zip(verifications) {
        if verification.status == Conformity::Unknown
            && !verification.rule_rows.has_explanation()
            && !has_explanation(frame)
        {
            return Err(format!(
                "system: the part {} is UNKNOWN without an explaining row",
                part.id
            ));
        }
    }
    Ok(())
}

/// The self-test of the system: the rule kinds of all parts, the files of all replies, and the
/// contract files of all parts with the system document. The collection request is the one of the
/// first part: each part reads the same snapshot, and the shell binds its identity (AD-438).
fn self_test(system: &System, frames: &[Map<String, Value>], digest: &str) -> Value {
    let tests: Vec<&Map<String, Value>> = frames
        .iter()
        .filter_map(|part| part.get("self_test").and_then(Value::as_object))
        .collect();
    let rules: Map<String, Value> = tests
        .iter()
        .flat_map(|test| test.get("contract").and_then(|c| c.get("rules")))
        .flat_map(|rules| rules.as_object().into_iter().flatten())
        .map(|(id, kind)| (id.clone(), kind.clone()))
        .collect();
    let other = |key: &str, word: &str| {
        let found = tests.iter().filter_map(|test| test.get(key));
        found
            .into_iter()
            .find(|value| value.get(word).is_none())
            .cloned()
    };
    let contract = other("contract", "rules").unwrap_or_else(|| json!({ "rules": rules }));
    let files: u64 = tests
        .iter()
        .filter_map(|test| test.get("reply").and_then(|r| r.get("files")))
        .filter_map(Value::as_u64)
        .sum();
    let reply = other("reply", "files").unwrap_or_else(|| json!({ "files": files }));
    let collects: Vec<&Value> = tests
        .iter()
        .filter_map(|test| test.get("collect"))
        .collect();
    let refused = collects.iter().find(|c| c.get("refused").is_some());
    let collect = match (refused, collects.first()) {
        (Some(refused), _) => (*refused).clone(),
        (None, Some(first)) => {
            let mut files: Map<String, Value> = collects
                .iter()
                .filter_map(|c| c.get("contract_files").and_then(Value::as_object))
                .flatten()
                .map(|(name, digest)| (name.clone(), digest.clone()))
                .collect();
            files.insert(system.document.0.clone(), json!(digest));
            let joined = json!({ "request": first.get("request"), "contract_files": files });
            joined
        }
        (None, None) => json!({ "refused": "system: no part ran the collector" }),
    };
    json!({ "contract": contract, "reply": reply, "collect": collect })
}

/// The text of a part that holds its whole contract (`unsupported.rules` is one text).
fn whole_contract(part: &Map<String, Value>) -> Option<&Value> {
    part.get("unsupported")?
        .get("rules")
        .filter(|rules| rules.is_string())
}

/// What the parts leave unsupported: the rules and sections of all parts, and a report reason.
/// A part that holds its whole contract names it in one text: the system keeps the first one.
fn unsupported(frames: &[Map<String, Value>]) -> Value {
    let parts: Vec<&Map<String, Value>> = frames
        .iter()
        .filter_map(|part| part.get("unsupported").and_then(Value::as_object))
        .collect();
    let mut joined = Map::new();
    for key in ["rules", "sections"] {
        let mut found = Map::new();
        let mut whole = None;
        for part in &parts {
            match part.get(key) {
                Some(Value::Object(entries)) => found.extend(entries.clone()),
                Some(text @ Value::String(_)) => whole = whole.or(Some(text)),
                _ => {}
            }
        }
        let value = whole.cloned().unwrap_or(Value::Object(found));
        joined.insert(key.to_owned(), value);
    }
    let report = parts
        .iter()
        .find_map(|part| part.get("report").filter(|r| !r.is_null()));
    joined.insert("report".to_owned(), report.cloned().unwrap_or(Value::Null));
    Value::Object(joined)
}

fn row(
    part: &SystemPart,
    frame: &Map<String, Value>,
    status: Conformity,
    verification: &Verification,
) -> PartRow<Conformity> {
    let request = frame
        .get("self_test")
        .and_then(|test| test.get("collect"))
        .and_then(|collect| collect.get("request"));
    let profile = request
        .and_then(|request| request.get("resolver"))
        .and_then(|resolver| resolver.get("language"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    PartRow {
        id: part.id.clone(),
        title: part.title.clone(),
        config: part.config.clone(),
        responsibilities: part.responsibilities.clone(),
        forbidden_responsibilities: part.forbidden_responsibilities.clone(),
        provides: part.provides.clone(),
        profile,
        status,
        rules: verification.rule_rows.rule_ids().cloned().collect(),
        rust_indirect_calls: frame.get("rust_indirect_calls").cloned(),
        platform_coverage: frame.get("platform_coverage").cloned(),
    }
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
