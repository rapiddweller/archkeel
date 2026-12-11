import hljs from "highlight.js/lib/core";
import python from "highlight.js/lib/languages/python";
import typescript from "highlight.js/lib/languages/typescript";
import rust from "highlight.js/lib/languages/rust";
import dart from "highlight.js/lib/languages/dart";

hljs.registerLanguage("python", python);
hljs.registerLanguage("typescript", typescript);
hljs.registerLanguage("rust", rust);
hljs.registerLanguage("dart", dart);

export function sourceTokens(lines: readonly string[], language?: string | null) {
  if (!language || !hljs.getLanguage(language)) return null;
  const text = lines.join("\n");
  const html = hljs.highlight(text, { language }).value;
  const code = new DOMParser().parseFromString(`<pre><code>${html}</code></pre>`, "text/html").querySelector("code");
  if (!code || code.textContent !== text) return null;
  const tokens: { classes: string; text: string }[][] = [[]];
  function visit(node: Node, classes: string) {
    if (node.nodeType === Node.TEXT_NODE) {
      const parts = (node.textContent ?? "").split("\n");
      for (const [i, part] of parts.entries()) {
        if (i > 0) tokens.push([]);
        if (part) tokens[tokens.length - 1].push({ classes, text: part });
      }
      return;
    }
    const next = node instanceof HTMLSpanElement ? [classes, ...node.classList].filter(Boolean).join(" ") : classes;
    node.childNodes.forEach(child => visit(child, next));
  }
  visit(code, "");
  return tokens;
}
