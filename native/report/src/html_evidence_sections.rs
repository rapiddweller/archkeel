// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Published windows and collection gaps, without a new verdict.

use super::frame::Frame;
use super::markup::{count, escape};

pub(super) fn windows(frame: &Frame) -> String {
    if frame.windows.is_empty() {
        return String::new();
    }
    let total: usize = frame.windows.values().map(Vec::len).sum();
    let mut html = format!(
        "<section class=\"rp-sec\" aria-labelledby=\"windows\"><h2 id=\"windows\">Windows</h2><p>{} recorded.</p>",
        count(total, "window")
    );
    for (rule, rows) in &frame.windows {
        html.push_str(&format!(
            "<details><summary>{} · {}</summary><ul>",
            escape(rule),
            count(rows.len(), "window")
        ));
        for row in rows {
            let path = row
                .runtime_site
                .as_ref()
                .map(|site| site.path.as_str())
                .or(row.file.as_deref())
                .unwrap_or("Site unavailable");
            let approval = row.approval.as_ref().map_or_else(
                || "Not approved".to_owned(),
                |item| {
                    format!(
                        "Approved · {} · {}",
                        escape(&item.premise_id),
                        escape(&item.approved_by)
                    )
                },
            );
            let line = row.line.map(|line| format!(":{line}")).unwrap_or_default();
            html.push_str(&format!(
                "<li><strong>{}</strong> · {} · {}{}<p>{}</p><p>{}</p><p>Evidence: {}</p></li>",
                escape(&row.id),
                approval,
                escape(path),
                line,
                escape(&row.cause),
                escape(&row.action),
                row.evidence
                    .iter()
                    .map(|id| escape(id))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        html.push_str("</ul></details>");
    }
    html.push_str("</section>");
    html
}

pub(super) fn coverage(frame: &Frame) -> String {
    if frame.collection_gaps.is_empty() {
        return String::new();
    }
    let mut html = format!("<section class=\"rp-sec\" aria-labelledby=\"coverage\"><h2 id=\"coverage\">Coverage gaps</h2><details><summary>{} recorded</summary><ul>", count(frame.collection_gaps.len(), "gap"));
    for gap in &frame.collection_gaps {
        html.push_str(&format!(
            "<li><strong>{}</strong> · {} · {}<p>Evidence: {}</p></li>",
            escape(&gap.kind),
            escape(&gap.reason),
            gap.subjects
                .iter()
                .map(|subject| escape(subject))
                .collect::<Vec<_>>()
                .join(", "),
            gap.evidence
                .iter()
                .map(|id| escape(id))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    html.push_str("</ul></details></section>");
    html
}
