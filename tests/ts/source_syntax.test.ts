// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT
import assert from "node:assert/strict";
import test from "node:test";
import hljs from "../../src/studio/node_modules/highlight.js/es/core.js";
import { sourceTokens } from "../../src/studio/src/inspector/source-syntax.js";

const SOURCES: Readonly<Record<string, readonly string[]>> = {
  python: ["def f(a):", '    """One', "    two <b> & 'three'\"\"\"", "", '    return f"{a}&lt;"', ""],
  typescript: ["const a = `x ${b < 1 && c > 2} y`;", "", "/* one", " * two */", 'f("&amp;", \'q\');'],
  rust: ["/// One <T> & two", "fn f<'a>(x: &'a str) -> bool {", "", '    x == "\\"&gt;"', "}"],
  dart: ["class A<T> {", "  /* one", "     two */", "  String f(int n) => 'n: ${n + 1} & <$n>';", "", "}"],
};

const linesOf = (tokens: ReturnType<typeof sourceTokens>) =>
  tokens?.map(line => line.map(token => token.text).join(""));

for (const [language, lines] of Object.entries(SOURCES)) {
  test(`${language}: the tokens keep the exact text of each line`, () => {
    assert.deepEqual(linesOf(sourceTokens(lines, language)), lines);
  });
}

test("a nested span keeps the classes of each open span", () => {
  assert.deepEqual(sourceTokens(["f'{a}b'"], "python"), [[
    { classes: "hljs-string", text: "f'" },
    { classes: "hljs-string hljs-subst", text: "{a}" },
    { classes: "hljs-string", text: "b'" },
  ]]);
});

test("a span that crosses a line break has its class on each line", () => {
  assert.deepEqual(sourceTokens(["/* one", "", "two */"], "typescript"), [
    [{ classes: "hljs-comment", text: "/* one" }], [], [{ classes: "hljs-comment", text: "two */" }],
  ]);
});

test("an unknown language has no tokens", () => {
  assert.equal(sourceTokens(["x"], "cobol"), null);
  assert.equal(sourceTokens(["x"], null), null);
});

test("markup that the reader does not know gives no tokens", t => {
  for (const value of ["<b>x</b>", '<span id="a">x</span>', "x&nbsp;y"]) {
    t.mock.method(hljs, "highlight", () => ({ value }));
    assert.equal(sourceTokens(["x"], "python"), null);
  }
});
