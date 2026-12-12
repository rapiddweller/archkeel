// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

"use strict";
const assert = require("node:assert/strict");
const crypto = require("node:crypto");
const path = require("node:path");
const test = require("node:test");
const ts = require("../../../../tools/browser-runtime/node_modules/typescript");
const runtime = require("./runtime.cjs");
const pages = require("./pages.cjs");

function observe(text, name = "probe.ts", options = {}) {
  const source = ts.createSourceFile(name, text, ts.ScriptTarget.Latest, true);
  const host = ts.createCompilerHost({ noLib: true });
  host.getSourceFile = (file) => file === name ? source : undefined;
  const program = ts.createProgram([name], { noLib: true, noResolve: true, allowJs: true }, host);
  return runtime({ ts, program, checker: program.getTypeChecker(), source, relative: (path) => path,
    gap() {}, ...options });
}

test("binds a bounded GET using the compiler's imported binding", () => {
  const facts = observe("import { get as fetch } from 'node:https';\nexport function request() { return fetch('https://service.test/ready'); }");
  const [http] = facts.http_gets;
  assert.equal(facts.http_gets.length, 1);
  assert.equal(http.caller, "request");
  assert.equal(http.call.line, 2);
  assert.equal(http.import.line, 1);
  assert.equal(http.url, "https://service.test/ready");
  assert.equal(observe("import { get } from 'node:http';\nfunction request(get) { return get('http://service.test/ready'); }").http_gets.length, 0);
  assert.equal(observe("import { get } from 'node:http';\nfunction request() { return get(url); }").http_gets[0].url, null);
});

test("a fresh local receiver stays bounded and reassignment opens a window", () => {
  const fresh = observe("export {}; const o = {}; Object.assign(o, { x: 1 });");
  assert.deepEqual(fresh.effects, []);
  const aliased = observe("export {}; let o = {}; ({ o } = source); Object.assign(o, { x: 1 });");
  assert.ok(aliased.effects.some(({ operation, kind }) => kind === "dynamic" && operation.expression === "Object.assign(o, { x: 1 })"));
  const parameter = observe("export function mutate(o: object) { Reflect.set(o, 'x', 1); }");
  assert.deepEqual(parameter.effects[0].operation.items, [["function_declaration", "mutate"]]);
  assert.equal(parameter.effects[0].kind, "dynamic");
});

test("keeps dynamic code and unresolved global access distinct", () => {
  const facts = observe("export {};\nconst callback = () => {}; setTimeout(callback, 1);\nsetTimeout(code, 1);\nglobalThis['Fun'+'ction'](code);\ntypeof window;\nwindow.open = callback;");
  assert.deepEqual(facts.effects.map(({ kind, operation }) => [kind, operation.place.line]), [
    ["write", 6], ["dynamic", 3], ["unresolved", 4],
  ]);
});

test("classic scripts publish written globals and module scripts do not", () => {
  const text = "var bound = 1;\nwindow.modified = 2;";
  const classic = observe(text, "script.js", { page: { module: false } });
  const module = observe(text, "script.js", { page: { module: true } });
  assert.deepEqual(classic.effects.map(({ operation }) => operation.place.line), [1, 2]);
  assert.deepEqual(module.effects.map(({ operation }) => operation.place.line), [2]);
  assert.equal(observe("import './dep.js';", "script.js", { page: { module: false } }).valid, false);
});

test("an assembled wrapper bounds shared names and rejects a computed wrapper", () => {
  const first = "let shared = 0;";
  const next = "shared = 2; function load() { eval(input); }";
  const code = `(function () {\n${first}\n${next}\n})();`;
  const ranges = [first, next].map((part) => [code.indexOf(part), code.indexOf(part) + part.length]);
  const facts = observe(code, "artifact.js", { page: { module: false, ranges } });
  assert.equal(facts.valid, true);
  assert.deepEqual(facts.effects.map(({ operation }) => operation.expression), ["eval(input)"]);
  assert.equal(observe(code.replace("();", "(source);"), "artifact.js", { page: { module: false, ranges } }).valid, false);
});

const digest = (buffer) => crypto.createHash("sha256").update(buffer).digest("hex");

function observePages(contents, pageInputs, assembly = null, aliases = {}) {
  const root = path.resolve("repo");
  const relative = (file) => path.relative(root, file).split(path.sep).join("/");
  const buffers = new Map(Object.entries(contents).map(([name, text]) => [name, text === null ? undefined : Buffer.from(text)]));
  const identity = (file) => aliases[relative(file)] || relative(file);
  const readBytes = (file) => buffers.get(identity(file));
  const real = (file) => file === path.resolve(root, "src") ? file
    : buffers.has(identity(file)) ? path.resolve(root, identity(file)) : undefined;
  const files = [...buffers.keys(), ...Object.keys(aliases)].filter((name) => name.startsWith("src/") && name.endsWith(".js"))
    .map((name) => ({ fileName: path.resolve(root, name) }));
  const scope = { roots: ["src"], assembly, page_inputs: pageInputs.map(({ path, ...data }) =>
    ({ path, digest: digest(buffers.get(path)), ...data })) };
  const gaps = [];
  const gap = (cause, reason, at) => gaps.push({ cause, reason, at });
  return { ...pages({ ts, root, relative, readBytes, real, files, scope, sha256: digest, gap }), gaps };
}

function observed(path, loads, details = {}) {
  return { path, state: { status: "observed", loads, gaps: [], base_uncertain: false,
    import_map: false, admission_incomplete: false, other_code: false, ...details } };
}

test("page routes keep exact written URLs and separate unresolved loads", () => {
  const page = "<script type='module' src='../Boot.js'></script>";
  const text = "import './dep.js'; import(target);";
  const byAlias = "window.changed = true;";
  const result = observePages({ "src/index.html": page, "Boot.js": text, "real.js": byAlias }, [
    observed("src/index.html", [{ kind: "url", url: "../Boot.js", line: 1, module: true }], { gaps: [5] }),
  ], null, { "dep.js": "real.js" });
  const lookup = (url) => result.loads.find((load) => load.url === url);
  assert.equal(lookup("../Boot.js").target.path, "Boot.js");
  assert.equal(lookup("./dep.js").target.path, "dep.js");
  assert.equal(lookup("./dep.js").target.identity, "real.js");
  assert.equal(lookup("./dep.js").target.writes[0].operation.place.file, "dep.js");
  assert.equal(result.loads.filter(({ target }) => target.kind === "unresolved").length, 2);
});

test("assembly maps effects to verified fragment bytes and separate alias loads retain standalone evidence", () => {
  const prefix = "(function () {\n";
  const part = "\nwindow.open = callback;";
  const suffix = "\n})();";
  const artifact = prefix + part + suffix;
  const page = `<script>${artifact}</script><script src="alias.js"></script>`;
  const assembly = { page: "src/index.html", manifest: "assembly.json" };
  const manifest = { artifact: "bundle.js", prefix, suffix, separator: "", parts: ["src/app.js"] };
  const prep = observed(assembly.page, [
    { kind: "inline", offset: 0, line: 1, module: false, prefix_lines: 0, body: { start: 8, end: 8 + artifact.length } },
    { kind: "url", url: "alias.js", module: false, line: 4 },
  ]);
  const manifestText = JSON.stringify(manifest);
  prep.assembly = { manifest, digest: digest(manifestText) };
  const contents = { [assembly.page]: page, [assembly.manifest]: manifestText, "bundle.js": artifact, "src/app.js": part };
  const { assembly: facts } = observePages(contents, [prep], assembly, { "src/alias.js": "src/app.js" });
  assert.equal(facts.complete, true);
  assert.equal(facts.fragments["src/app.js"].standalone, true);
  const [effect] = facts.fragments["src/app.js"].effects;
  assert.equal(effect.operation.place.file, "src/app.js");
  assert.equal(effect.operation.place.line, 2);
  assert.equal(effect.operation.expression, "window.open = callback");
  const inlineOnly = { ...prep, state: { ...prep.state, loads: prep.state.loads.slice(0, 1) } };
  const aliasedFragment = observePages(contents, [inlineOnly], assembly, { "src/alias.js": "src/app.js" });
  assert.equal(aliasedFragment.assembly.fragments["src/alias.js"].standalone, false);
  assert.deepEqual(aliasedFragment.assembly.fragments["src/alias.js"].effects, []);
  const refused = observePages({ ...contents, "src/app.js": "alert(1);" }, [prep], assembly);
  assert.equal(refused.assembly.complete, false);
  assert.deepEqual(refused.assembly.fragments["src/app.js"].effects, []);
});

test("export assignment requires a local written value", () => {
  const known = observe("class Local {} export = Local;");
  assert.deepEqual(known.effects, []);
  const dynamic = observe("export = create();");
  assert.deepEqual(dynamic.effects.map(({ kind, operation }) => [kind, operation.expression]), [["export", "export = create();"]]);
});

test("preserves receiver classifications for writes and loops", () => {
  const facts = observe("export {}; class C { m() { this.x = 1; (this as any)['y'] = 2; } } const t = { a: 1 }; t.valueOf().__proto__ = replacement;");
  assert.deepEqual(facts.effects, []);
  const loop = observe("export {}; class C { m(x) { for (this[k] of x) {} } }");
  assert.deepEqual(loop.effects.map(({ kind, operation }) => [kind, operation.expression]), [["dynamic", "this[k]"]]);
});


test("a TSX constructor can initialize its private field", () => {
  const facts = observe("export class Service { private secret: string; constructor(secret: string) { this.secret = secret; } }\nexport const Button = () => <button/>;", "api.tsx");
  assert.deepEqual(facts.effects, []);
});

test("distinguishes failure to read a script from failure to parse its bytes", () => {
  const page = "src/index.html";
  const { loads } = observePages({ [page]: "", "bad.js": "function broken(\n", "unreadable.js": null }, [
    observed(page, [
      { kind: "url", url: "../bad.js", line: 1, module: false },
      { kind: "url", url: "../unreadable.js", line: 2, module: false },
    ]),
  ]);
  const byUrl = (url) => loads.find((load) => load.url === url).target.reason;
  assert.equal(byUrl("../bad.js"), "cannot parse the script at its static URL");
  assert.equal(byUrl("../unreadable.js"), "cannot read the script at its static URL");
});

test("script-capable SVG markup adds a scoped collection gap", () => {
  const unsafe = "src/hidden.svg";
  const inert = "src/icon.svg";
  const { loads, gaps } = observePages({ [unsafe]: "<svg><script>run()</script></svg>", [inert]: "<svg/>" }, [
    { path: unsafe, state: { status: "svg", other_code: true } },
    { path: inert, state: { status: "svg", other_code: false } },
  ]);
  assert.deepEqual(loads, []);
  assert.deepEqual(gaps, [{ cause: "unread", reason: "Source file under the scan roots is a code form that the collector does not read: src/hidden.svg: scripts of SVG images", at: undefined }]);
});

test("createRequire follows compiler bindings without treating a shadow as a loader", () => {
  const effects = observe([
    "import { createRequire as build } from 'node:module';",
    "import * as mod from 'module';",
    "build(import.meta.url)('./hidden');",
    "mod.createRequire(import.meta.url);",
    "function local(build) { build('safe'); }",
  ].join("\n")).effects;
  assert.deepEqual(effects.map(e => [e.kind,e.operation.place.line]), [["dynamic",3],["dynamic",4]]);
});
