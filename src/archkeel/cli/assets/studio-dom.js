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
export function svgElement(name, attributes, parent) {
    const item = svgMakers[name]();
    for (const [key, value] of Object.entries(attributes))
        item.setAttribute(key, String(value));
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
