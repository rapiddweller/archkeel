// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The architecture section (AD-606): one line of counts and the Explorer. The counts and the
//! Explorer read the same payload, so the line and the picture name the same components.

use serde_json::Value;

use super::atlas::{self, Marks};
use super::cases::Names;
use super::explorer;
use super::frame::Frame;
use super::markup::{count, escape};
use super::places::{Kind, Places};

/// The marks of the components of the contract, without the boxes of the layers and the groups.
fn components(payload: &Value, marks: Marks) -> Vec<(bool, bool)> {
    payload["atlas"]["components"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(marks)
        .filter(|(c, _)| c["is_component"] == true)
        .map(|(_, mark)| mark)
        .collect()
}

/// The violated places that name no module of a component.
fn outside(places: &Places, names: &Names<'_>) -> usize {
    places
        .every()
        .filter(|kind| match kind {
            Kind::Import { source, .. } => names.component(source).is_none(),
            Kind::Cycle(cycle) => cycle.members.iter().all(|m| names.component(m).is_none()),
        })
        .count()
}

pub(super) fn section(frame: &Frame, places: &Places, names: &Names<'_>) -> String {
    let Some((payload, marks)) = atlas::payload(frame, places, names) else {
        return String::new();
    };
    let all = components(&payload, marks);
    let failing = all.iter().filter(|(violation, _)| *violation).count();
    let unknown = all.iter().filter(|(_, gap)| *gap).count();
    let modules = payload["atlas"]["modules"].as_array().map_or(0, Vec::len);
    let lost = outside(places, names);
    let mut lede = format!(
        "{}, {}. {} with a violation, {} with an open gap.",
        count(all.len(), "component"),
        count(modules, "module"),
        failing,
        unknown
    );
    if let Some(note) = payload["atlas"]["language_note"].as_str() {
        lede.push(' ');
        lede.push_str(&escape(note));
    }
    if frame
        .explorer
        .as_ref()
        .is_none_or(|parts| parts.is_empty() || parts.iter().any(|part| part.imports.is_none()))
    {
        lede.push_str(" Static import records are not available in this frame.");
    }
    if lost > 0 {
        lede.push_str(&format!(
            " {} outside any component (the module has no owner in the contract): assign the package \
of its module to a component of the contract, a root package too. See the violations below.",
            count(lost, "violation")
        ));
        if places.total > places.shown.len() {
            lede.push_str(&format!(
                " <a href=\"#violations\">The list shows {} of {} violated places.</a>",
                places.shown.len(),
                places.total
            ));
        }
    }
    if !frame.named.is_empty() {
        lede.push_str(&format!(
            " See <a href=\"#unknown\">Unknown</a> for {} with no component.",
            count(frame.named.len(), "gap")
        ));
    }
    format!(
        "<section class=\"rp-sec\" aria-labelledby=\"arch\"><h2 class=\"h2\" id=\"arch\">Architecture</h2>\
<p class=\"body-sm rp-lede\">{lede} Open a box to see its parts; As-Is, Target and Diff switch the view.</p>\n{}</section>\n",
        explorer::section(&payload)
    )
}

#[cfg(test)]
mod tests {
    use super::components;
    use serde_json::json;

    #[test]
    fn component_counts_exclude_display_groups() {
        let mut payload = json!({"atlas": {"components": [
            {"is_component": true}, {"is_component": true},
            {"is_component": false, "layer_rank": 0},
            {"is_component": false, "system_part": true}
        ]}});
        for _ in 0..19 {
            payload["atlas"]["components"]
                .as_array_mut()
                .unwrap()
                .push(json!({"is_component": false, "directory": true}));
        }
        let mut marks = vec![(true, false), (false, true), (true, true), (true, true)];
        marks.extend(vec![(true, true); 19]);
        assert_eq!(
            components(&payload, marks),
            vec![(true, false), (false, true)]
        );
    }
}
