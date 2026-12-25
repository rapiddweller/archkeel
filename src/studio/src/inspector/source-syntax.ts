import hljs from "highlight.js/lib/core";
import python from "highlight.js/lib/languages/python";
import typescript from "highlight.js/lib/languages/typescript";
import rust from "highlight.js/lib/languages/rust";
import dart from "highlight.js/lib/languages/dart";

hljs.registerLanguage("python", python);
hljs.registerLanguage("typescript", typescript);
hljs.registerLanguage("rust", rust);
hljs.registerLanguage("dart", dart);

// highlight.js returns only these escapes, class spans and text. Other markup fails the text check below.
const ESCAPED: Readonly<Record<string, string>> = { "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": '"', "&#x27;": "'" };
const MARKUP = /<span class="([^"]*)">|(<\/span>)|(\n)|([^<\n]+)/g;

export function sourceTokens(lines: readonly string[], language?: string | null) {
  if (!language || !hljs.getLanguage(language)) return null;
  const tokens: { classes: string; text: string }[][] = [[]];
  const open: string[] = [];
  for (const [, classes, close, lineBreak, escaped] of hljs.highlight(lines.join("\n"), { language }).value.matchAll(MARKUP)) {
    if (classes !== undefined) open.push(classes);
    else if (close) open.pop();
    else if (lineBreak) tokens.push([]);
    else {
      const text = escaped.replace(/&(?:amp|lt|gt|quot|#x27);/g, entity => ESCAPED[entity]);
      tokens[tokens.length - 1].push({ classes: open.join(" "), text });
    }
  }
  const same = tokens.map(line => line.map(token => token.text).join("")).join("\n") === lines.join("\n");
  return same ? tokens : null;
}
