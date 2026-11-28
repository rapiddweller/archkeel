export function get(id) {
    const node = document.getElementById(id);
    if (!node)
        throw new Error("Missing Studio element: " + id);
    return node;
}
export const canvas = get("canvas");
export const viewport = get("viewport");
export const cards = get("cards");
export const details = get("details");
export const notice = get("notice");
const htmlMakers = {
    p: () => document.createElement("p"),
    span: () => document.createElement("span"),
    div: () => document.createElement("div"),
    strong: () => document.createElement("strong"),
    h2: () => document.createElement("h2"),
    h3: () => document.createElement("h3"),
    section: () => document.createElement("section"),
    li: () => document.createElement("li"),
    ul: () => document.createElement("ul"),
    small: () => document.createElement("small"),
    button: () => document.createElement("button"),
    textarea: () => document.createElement("textarea"),
    summary: () => document.createElement("summary"),
    pre: () => document.createElement("pre"),
    label: () => document.createElement("label"),
    form: () => document.createElement("form"),
    details: () => document.createElement("details"),
    aside: () => document.createElement("aside"),
    article: () => document.createElement("article"),
};
export function element(tag, text = "", className) {
    const result = htmlMakers[tag]();
    result.textContent = text;
    if (className)
        result.className = className;
    return result;
}
export function button(text, action, className) {
    const result = element("button", text, className);
    result.type = "button";
    result.addEventListener("click", () => Promise.resolve().then(action).catch(showError));
    return result;
}
export function showError(error, retry) {
    notice.replaceChildren(element("span", error instanceof Error ? error.message : "The request failed."));
    if (retry)
        notice.append(" ", button("Retry", retry));
}
const svgNamespace = "http://www.w3.org/2000/svg";
const svgMakers = {
    svg: () => document.createElementNS(svgNamespace, "svg"),
    g: () => document.createElementNS(svgNamespace, "g"),
    defs: () => document.createElementNS(svgNamespace, "defs"),
    marker: () => document.createElementNS(svgNamespace, "marker"),
    path: () => document.createElementNS(svgNamespace, "path"),
    circle: () => document.createElementNS(svgNamespace, "circle"),
    text: () => document.createElementNS(svgNamespace, "text"),
    animateMotion: () => document.createElementNS(svgNamespace, "animateMotion"),
};
// The attributes that Studio sets on an SVG element, one literal `setAttribute` call each (AD-1460): the browser-entry
// reader holds a `setAttribute` whose name it cannot read, because a name can be `src` or `href`. A new attribute is a
// compile error until it is added here.
const attributeSetters = {
    class: (item, value) => item.setAttribute("class", value),
    status: (item, value) => item.setAttribute("status", value),
    now: (item, value) => item.setAttribute("now", value),
    cx: (item, value) => item.setAttribute("cx", value),
    cy: (item, value) => item.setAttribute("cy", value),
    r: (item, value) => item.setAttribute("r", value),
    x: (item, value) => item.setAttribute("x", value),
    y: (item, value) => item.setAttribute("y", value),
    "text-anchor": (item, value) => item.setAttribute("text-anchor", value),
    path: (item, value) => item.setAttribute("path", value),
    dur: (item, value) => item.setAttribute("dur", value),
    fill: (item, value) => item.setAttribute("fill", value),
    "aria-hidden": (item, value) => item.setAttribute("aria-hidden", value),
    unknown: (item, value) => item.setAttribute("unknown", value),
    viewBox: (item, value) => item.setAttribute("viewBox", value),
    d: (item, value) => item.setAttribute("d", value),
    width: (item, value) => item.setAttribute("width", value),
    height: (item, value) => item.setAttribute("height", value),
    id: (item, value) => item.setAttribute("id", value),
    refX: (item, value) => item.setAttribute("refX", value),
    refY: (item, value) => item.setAttribute("refY", value),
    markerWidth: (item, value) => item.setAttribute("markerWidth", value),
    markerHeight: (item, value) => item.setAttribute("markerHeight", value),
    markerUnits: (item, value) => item.setAttribute("markerUnits", value),
    orient: (item, value) => item.setAttribute("orient", value),
    "data-map-edge": (item, value) => item.setAttribute("data-map-edge", value),
    "marker-end": (item, value) => item.setAttribute("marker-end", value),
    pathLength: (item, value) => item.setAttribute("pathLength", value),
};
function isSvgAttribute(key) {
    return Object.hasOwn(attributeSetters, key);
}
export function svgElement(name, attributes, parent) {
    const item = svgMakers[name]();
    for (const [key, value] of Object.entries(attributes)) {
        if (isSvgAttribute(key))
            attributeSetters[key](item, String(value));
    }
    parent.append(item);
    return item;
}
export function breakPath(node, text) {
    node.replaceChildren();
    for (const part of text.split(/(?<=[./])/))
        node.append(part, document.createElement("wbr"));
    node.title = text;
    return node;
}
