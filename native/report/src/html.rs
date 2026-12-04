// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static presentation of the frame assembled from one typed ruling. No verdict is inferred here.

use serde::Serialize;
use serde_json::{Map, Value};

#[path = "html_arch.rs"]
mod arch;
#[path = "html_atlas.rs"]
mod atlas;
#[path = "html_atlas_dirs.rs"]
mod atlas_dirs;
#[path = "html_atlas_groups.rs"]
mod atlas_groups;
#[path = "html_atlas_levels.rs"]
mod atlas_levels;
#[path = "html_atlas_members.rs"]
mod atlas_members;
#[path = "html_atlas_node.rs"]
mod atlas_node;
#[path = "html_atlas_tree.rs"]
mod atlas_tree;
#[path = "html_cases.rs"]
mod cases;
#[path = "html_causes.rs"]
mod causes;
#[path = "html_components.rs"]
mod components;
#[path = "html_evidence_sections.rs"]
mod evidence_sections;
#[path = "html_explorer.rs"]
mod explorer;
#[path = "html_footer.rs"]
mod footer;
#[path = "html_frame.rs"]
mod frame;
#[path = "html_text.rs"]
mod markup;
#[path = "html_places.rs"]
mod places;
#[path = "html_rules.rs"]
mod rules;
#[path = "html_shell.rs"]
mod shell;
#[path = "html_status.rs"]
mod status;
#[path = "html_unknown.rs"]
mod unknown;
#[path = "html_verdict.rs"]
mod verdict;

/// A presentation of the corresponding frame, carried beside it in the scan response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HtmlPage {
    protocol: &'static str,
    /// The verdict that the frame supplies, if any.
    pub status: Option<crate::head::Status>,
    /// The complete HTML document.
    pub document: String,
}

pub(super) fn render(frame: &Map<String, Value>) -> HtmlPage {
    let value = Value::Object(frame.clone());
    let view = frame::Frame::of(&value);
    let places = places::Places::of(&view);
    let names = cases::Names::of(&view);
    let subject = if view.head.is_empty() {
        format!("Report \u{b7} {}", status::run_word(view.status))
    } else {
        format!(
            "Report \u{b7} {} \u{b7} commit {}",
            status::run_word(view.status),
            view.head
        )
    };
    let mut page = shell::start(&subject);
    page.push_str(&verdict::section(&view, &places));
    if view.topology.is_some() && frame.get("collection_gaps").is_some_and(Value::is_array) {
        page.push_str("<section id=\"gap-records-file\">Gap records file unavailable.</section>");
    }
    let architecture = arch::section(&view, &places, &names);
    let violations = cases::section(&view, &places, &names);
    let unknown = unknown::section(&view, &names);
    let windows = evidence_sections::windows(&view);
    let coverage = evidence_sections::coverage(&view);
    let rules = rules::section(&view);
    let links = [
        ("arch", "Architecture", &architecture),
        ("violations", "Violations", &violations),
        ("windows", "Windows", &windows),
        ("coverage", "Coverage gaps", &coverage),
        ("unknown", "Unknown and coverage gaps", &unknown),
        ("rules", "Rules", &rules),
    ];
    page.push_str("<nav class=\"rp-sec\" aria-label=\"Report contents\"><h2>Contents</h2><ul>");
    for (id, label, content) in links {
        if !content.is_empty() {
            page.push_str(&format!("<li><a href=\"#{id}\">{label}</a></li>"));
        }
    }
    page.push_str("</ul></nav>");
    page.push_str(&architecture);
    page.push_str(&violations);
    page.push_str(&windows);
    page.push_str(&coverage);
    page.push_str(&unknown);
    if !view.notes.is_empty() {
        page.push_str("<section class=\"rp-sec\"><h2>Notes</h2><ul>");
        for note in &view.notes {
            page.push_str(&format!(
                "<li><strong>{}</strong>: {}</li>",
                markup::escape(&note.code),
                markup::escape(&note.text)
            ));
        }
        page.push_str("</ul></section>");
    }
    page.push_str(&components::section(&view, &places, &names));
    page.push_str(&rules);
    page.push_str(&footer::section(&view));
    page.push_str(shell::END);
    HtmlPage {
        protocol: "archkeel-core-html-1",
        status: view.status,
        document: page,
    }
}

#[cfg(test)]
#[path = "html_blocks_tests.rs"]
mod blocks_tests;
#[cfg(test)]
#[path = "html_explorer_tests.rs"]
mod explorer_tests;
#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
