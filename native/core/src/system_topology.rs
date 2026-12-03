// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Draw system-part groups for the HTML page without changing the published frame.

use archkeel_collect::{System, SystemPart};
use serde_json::{json, Map, Value};

pub(crate) fn page(system: &System, frame: &Map<String, Value>) -> archkeel_report::HtmlPage {
    let mut display = frame.clone();
    let Some(topology) = display.get_mut("topology") else {
        return archkeel_report::page(frame);
    };
    if let Some(components) = topology["components"].as_array_mut() {
        add_part_boxes(components, &system.parts);
    }
    for layer in topology["layers"].as_array_mut().into_iter().flatten() {
        if let Some(part) = layer["part"].as_str() {
            layer["part"] = json!(format!("PART:{part}"));
        }
    }
    archkeel_report::page(&display)
}

fn add_part_boxes(components: &mut Vec<Value>, parts: &[SystemPart]) {
    let Some(sample) = components.first().and_then(Value::as_object) else {
        return;
    };
    let boxes: Vec<_> = parts.iter().map(|part| part_box(part, sample)).collect();
    for component in components.iter_mut().filter(|row| row["parent"].is_null()) {
        if let Some(part) = component["part"].as_str() {
            component["parent"] = json!(format!("PART:{part}"));
        }
    }
    components.extend(boxes);
}

fn part_box(part: &SystemPart, sample: &Map<String, Value>) -> Value {
    let mut row: Map<String, Value> = sample
        .keys()
        .map(|key| (key.clone(), Value::Null))
        .collect();
    for key in ["packages", "exact_modules", "planned_public", "provenance"] {
        row.insert(key.to_owned(), json!([]));
    }
    row.insert("id".to_owned(), json!(format!("PART:{}", part.id)));
    row.insert("name".to_owned(), json!(part.title));
    row.insert("planned".to_owned(), json!(false));
    row.insert("public".to_owned(), json!(part.provides));
    row.insert("responsibilities".to_owned(), json!(part.responsibilities));
    row.insert(
        "forbidden_responsibilities".to_owned(),
        json!(part.forbidden_responsibilities),
    );
    Value::Object(row)
}
