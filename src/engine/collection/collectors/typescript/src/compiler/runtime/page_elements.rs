// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The elements, types and attributes that a script can create without an address or code.

/// Elements that a script can create: they load no document and run no code.
pub(super) fn inert_element(name: &str) -> bool {
    const SVG: &[&str] = &[
        "circle",
        "clipPath",
        "defs",
        "desc",
        "ellipse",
        "g",
        "line",
        "linearGradient",
        "marker",
        "mask",
        "path",
        "pattern",
        "polygon",
        "polyline",
        "radialGradient",
        "rect",
        "stop",
        "svg",
        "symbol",
        "text",
        "textPath",
        "tspan",
    ];
    SVG.contains(&name)
        || matches!(name, "a" | "area" | "form" | "button" | "input")
        || crate::page_documents::inert(name) && !matches!(name, "script" | "base" | "meta")
}

/// Values of `type` that make no element a script.
pub(super) fn inert_type(value: &str) -> bool {
    matches!(
        value,
        "button"
            | "checkbox"
            | "color"
            | "date"
            | "email"
            | "file"
            | "hidden"
            | "number"
            | "password"
            | "radio"
            | "range"
            | "reset"
            | "search"
            | "submit"
            | "tel"
            | "text"
            | "time"
            | "url"
    )
}

/// Attributes that a script can set by a literal name: no address, no code, no target.
pub(super) fn inert_attribute(name: &str) -> bool {
    const MORE: &[&str] = &[
        "alt",
        "checked",
        "colspan",
        "cx",
        "cy",
        "d",
        "disabled",
        "dx",
        "dy",
        "fill",
        "for",
        "height",
        "markerHeight",
        "markerWidth",
        "marker-end",
        "marker-start",
        "max",
        "min",
        "name",
        "offset",
        "open",
        "orient",
        "pathLength",
        "placeholder",
        "points",
        "preserveAspectRatio",
        "r",
        "readonly",
        "refX",
        "refY",
        "rowspan",
        "rx",
        "ry",
        "scope",
        "selected",
        "stroke",
        "stroke-dasharray",
        "stroke-dashoffset",
        "stroke-width",
        "text-anchor",
        "transform",
        "value",
        "viewBox",
        "width",
        "wrap",
        "x",
        "x1",
        "x2",
        "y",
        "y1",
        "y2",
    ];
    MORE.contains(&name)
        || name.starts_with("data-")
        || crate::page_documents::plain_attribute(name)
}
