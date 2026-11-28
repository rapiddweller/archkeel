type ButtonId = "zoom-in" | "zoom-out" | "story-back" | "story-next" | "story-play" |
  "inspector-toggle" | "structure-toggle" | "map" | "story" | "more" | "previous";

export function get(id: "search"): HTMLInputElement;
export function get(id: ButtonId): HTMLButtonElement;
export function get(id: string): HTMLElement;
export function get(id: string): HTMLElement {
  const node = document.getElementById(id);
  if (!node) throw new Error("Missing Studio element: " + id);
  return node;
}
export const canvas = get("canvas");
export const viewport = get("viewport");
export const cards = get("cards");
export const details = get("details");
export const notice = get("notice");

// A closed factory with literal calls (AD-1460): the browser-entry reader holds a createElement whose tag it cannot
// read, so every tag that Studio makes is one literal call here. A new tag is a compile error until it is added to the
// union and to the table.
type HtmlTag =
  | "p" | "span" | "div" | "strong" | "h2" | "h3" | "section" | "li" | "ul" | "small" | "button" | "textarea"
  | "summary" | "pre" | "label" | "form" | "details" | "aside" | "article";
const htmlMakers: { [K in HtmlTag]: () => HTMLElementTagNameMap[K] } = {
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

export function element<K extends HtmlTag>(
  tag: K, text = "", className?: string,
): HTMLElementTagNameMap[K] {
  const result = htmlMakers[tag]();
  result.textContent = text;
  if (className) result.className = className;
  return result;
}
export function button(text: string, action: () => unknown, className?: string): HTMLButtonElement {
  const result = element("button", text, className);
  result.type = "button";
  result.addEventListener("click", () => Promise.resolve().then(action).catch(showError));
  return result;
}
export function showError(error: unknown, retry?: () => unknown): void {
  notice.replaceChildren(element("span", error instanceof Error ? error.message : "The request failed."));
  if (retry) notice.append(" ", button("Retry", retry));
}

const svgNamespace = "http://www.w3.org/2000/svg";
type SvgName = "svg" | "g" | "defs" | "marker" | "path" | "circle" | "text" | "animateMotion";
const svgMakers: { [K in SvgName]: () => SVGElementTagNameMap[K] } = {
  svg: () => document.createElementNS(svgNamespace, "svg"),
  g: () => document.createElementNS(svgNamespace, "g"),
  defs: () => document.createElementNS(svgNamespace, "defs"),
  marker: () => document.createElementNS(svgNamespace, "marker"),
  path: () => document.createElementNS(svgNamespace, "path"),
  circle: () => document.createElementNS(svgNamespace, "circle"),
  text: () => document.createElementNS(svgNamespace, "text"),
  animateMotion: () => document.createElementNS(svgNamespace, "animateMotion"),
};

export function svgElement<K extends SvgName>(name: K, attributes: Record<string, string | number>, parent: Element) {
  const item = svgMakers[name]();
  for (const [key, value] of Object.entries(attributes)) item.setAttribute(key, String(value));
  parent.append(item);
  return item;
}

export function breakPath<T extends HTMLElement>(node: T, text: string): T {
  node.replaceChildren();
  for (const part of text.split(/(?<=[./])/)) node.append(part, document.createElement("wbr"));
  node.title = text;
  return node;
}
