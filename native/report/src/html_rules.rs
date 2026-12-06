// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules that hold, one line for each, folded by rule kind (AD-498). A rule that fails or is
//! UNKNOWN has its own block above; here a reader finds each other rule by name.

use std::collections::BTreeMap;

use super::frame::Frame;
use super::markup::{count, escape};
use super::status::run_word;
use crate::head::{RuleVerdict, Status};

fn group(frame: &Frame, verdict: RuleVerdict) -> BTreeMap<String, Vec<String>> {
    let mut kinds: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let rows = frame.rules.iter().filter(|(_, row)| row.1 == verdict);
    for (id, row) in rows.filter(|(id, _)| !frame.premises.contains_key(*id)) {
        kinds
            .entry(row.0.replace('_', " "))
            .or_default()
            .push(id.clone());
    }
    kinds
}

fn fold(heading: &str, kinds: &BTreeMap<String, Vec<String>>) -> String {
    let mut html = format!("<h3 class=\"caption rp-group\">{heading}</h3>");
    for (kind, ids) in kinds {
        let lines: String = ids
            .iter()
            .map(|id| {
                format!(
                    "<li class=\"body-sm\"><span class=\"rp-code\">{}</span></li>",
                    escape(id)
                )
            })
            .collect();
        html.push_str(&format!(
            "<details class=\"rp-fold rp-grp\"><summary class=\"caption\">{} &#183; {}</summary>\
<ul class=\"rp-ev\">{lines}</ul></details>",
            escape(kind),
            count(ids.len(), "rule")
        ));
    }
    html
}

/// The passing run's recorded status and premises (#1549).
pub(super) fn qualifier(frame: &Frame) -> Option<String> {
    match (frame.status, frame.assuming.as_ref()) {
        (status @ Some(Status::Pass | Status::ConditionalPass), Some(words)) => {
            Some(format!("{} under {words}", run_word(status)))
        }
        _ => None,
    }
}

/// The rules that hold only under a premise of the contract (AD-664, #1549), each with its
/// premises: the trojan horse sites and the stated external users.
fn assumed(frame: &Frame, verdict: RuleVerdict, word: &str) -> String {
    let lines: String = frame
        .premises
        .iter()
        .filter(|(id, _)| frame.rules.get(*id).is_some_and(|row| row.1 == verdict))
        .map(|(id, premises)| {
            let subjects: Vec<&str> = premises.iter().map(|p| p.subject.as_str()).collect();
            format!(
                "<li class=\"body-sm\"><span class=\"rp-code\">{}</span> {}</li>",
                escape(id),
                escape(&subjects.join(", "))
            )
        })
        .collect();
    if lines.is_empty() {
        return lines;
    }
    format!(
        "<h3 class=\"caption rp-group\">{word} UNDER PREMISES</h3><ul class=\"rp-ev\">{lines}</ul>"
    )
}

/// The section of the rules that hold, or nothing when there are none.
pub(super) fn section(frame: &Frame) -> String {
    let pass = group(frame, RuleVerdict::Pass);
    let held = frame.rules_with(RuleVerdict::Pass) + frame.rules_with(RuleVerdict::ConditionalPass);
    if held == 0 {
        return String::new();
    }
    let mut html = format!(
        "<section class=\"rp-sec\" aria-labelledby=\"rules\"><h2 class=\"h2\" id=\"rules\">Rules</h2>\
<p class=\"body-sm rp-lede\">{} hold, {} fail, {} are unknown.</p>\
<details class=\"rp-fold\"><summary class=\"caption\">The rules that hold, by kind: one line each</summary>",
        count(held, "rule"),
        frame.rules_with(RuleVerdict::Fail),
        frame.rules_with(RuleVerdict::Unknown)
    );
    if !pass.is_empty() {
        html.push_str(&fold("RULES THAT HOLD", &pass));
    }
    html.push_str(&assumed(
        frame,
        RuleVerdict::Pass,
        run_word(Some(Status::Pass)),
    ));
    html.push_str(&assumed(
        frame,
        RuleVerdict::ConditionalPass,
        run_word(Some(Status::ConditionalPass)),
    ));
    html.push_str("</details></section>\n");
    html
}
