// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { test } = require("node:test");
const ts = require("../../../../tools/browser-runtime/node_modules/typescript");
const imports = require("./imports.cjs");
const installed = require("./installed.cjs");

function observe(files, overrides = {}, bundler = false, picked = Object.keys(files), closure) {
  const relative = (file) => path.posix.relative("/repo", file);
  const bytes = new Map(Object.entries(files).map(([file, value]) => ["/repo/" + file, value]));
  const options = { module: ts.ModuleKind.CommonJS, moduleResolution: ts.ModuleResolutionKind.Node10,
    noLib: true, ...overrides };
  const host = Object.assign(ts.createCompilerHost(options), {
    getCurrentDirectory: () => "/repo",
    readFile: (file) => closure?.unread === file ? undefined : bytes.get(file),
    fileExists: (file) => bytes.has(file),
    directoryExists: (dir) => [...bytes.keys()].some((file) => file.startsWith(dir + "/")),
  });
  const selected = new Set(picked.filter((file) => !file.includes("node_modules/")));
  let parseOptions;
  const parse = host.getSourceFile;
  host.getSourceFile = (name, options) => {
    parseOptions ??= options;
    return parse(name, options);
  };
  const program = ts.createProgram([...selected].map((file) => "/repo/" + file), options, host);
  const source = program.getSourceFile("/repo/app.ts");
  const gaps = [];
  const installedEntries = [];
  const context = { ts, program, checker: program.getTypeChecker(), source, relative,
    host, parseOptions, selected, excluded: new Set(), bundler, installedEntries, real: closure?.real, gap: (cause, reason, at) => gaps.push({ cause, reason, at }) };
  const rows = imports(context);
  if (closure) installed(context);
  return { rows, gaps };
}

test("compiler exports retain the publication route of each written binding", () => {
  const { rows, gaps } = observe({
    "app.ts": "import * as ns from './barrel';\nimport value, {type T as Input, renamed as call} from './barrel';",
    "barrel.ts": "export * from './middle'; export { f as renamed, default } from './lib';",
    "middle.ts": "export { f, type T } from './lib';",
    "lib.ts": "export default 0; export function f() {} export type T = number;",
  });
  assert.deepEqual(gaps, []);
  assert.deepEqual(rows.map(({ symbol, binding, type_only, reexport_chain }) =>
    [symbol, binding, type_only, reexport_chain.map(({ file, symbol }) => file + ":" + symbol)]), [
    ["T", "ns", false, ["barrel.ts:T", "middle.ts:T", "lib.ts:T"]],
    ["default", "ns", false, ["barrel.ts:default", "lib.ts:default"]],
    ["f", "ns", false, ["barrel.ts:f", "middle.ts:f", "lib.ts:f"]],
    ["renamed", "ns", false, ["barrel.ts:renamed", "lib.ts:f"]],
    ["default", "value", false, ["barrel.ts:default", "lib.ts:default"]],
    ["T", "Input", true, ["barrel.ts:T", "middle.ts:T", "lib.ts:T"]],
    ["renamed", "call", false, ["barrel.ts:renamed", "lib.ts:f"]],
  ]);
  assert.ok(rows.every((row) => row.symbols_known && row.route_complete));
});

test("incomplete star exports, missing names and missing files keep their evidence gaps", () => {
  const { rows, gaps } = observe({
    "app.ts": "import * as ns from './barrel'; import { visible, missing } from './barrel'; import './lost';",
    "barrel.ts": "export * from './lost'; export const visible = 1;",
  });
  assert.deepEqual(rows.map(({ symbol, symbols_known, route_complete }) => [symbol, symbols_known, route_complete]), [
    [null, false, false], ["visible", true, true], ["missing", false, false], [null, false, null],
  ]);
  assert.deepEqual(rows[3].target, { kind: "unresolved", reason: "Unresolved module: ./lost" });
  assert.ok(gaps.some((gap) => gap.at.line === 1 && gap.reason.includes("./lost")));
});

test("written dynamic imports, unbound import types and computed imports remain distinct", () => {
  const { rows, gaps } = observe({
    "app.ts": "const emoji = '𝄞'; const a = import(/* c */ `./lib`);\n"
      + "type T = typeof import('./lib').f;\nexport const b = import(`./${emoji}`);\n",
    "lib.ts": "export const f = 2;",
  });
  assert.deepEqual(gaps, []);
  assert.deepEqual(rows.map(({ form, specifier, type_only, module_level, fixed_runtime_load, symbols_known }) =>
    [form, specifier, type_only, module_level, fixed_runtime_load, symbols_known]), [
    ["dynamic_import", "./lib", false, false, false, false],
    ["import_type", "./lib", true, false, false, false],
    ["dynamic_import", null, false, false, false, false],
  ]);
  assert.equal(rows[0].site.column, "const emoji = '𝄞'; const a = ".length + 1);
  assert.equal(rows[1].site.column, "type T = ".length + 1);
  assert.equal(rows[0].target.file, "lib.ts");
  assert.ok(rows[2].operation);
});

test("only the unshadowed CommonJS loader creates a fixed runtime load", () => {
  const { rows, gaps } = observe({
    "app.ts": "export const loaded = require('./lib');\n"
      + "function shadow(require: (s: string) => unknown) { return require('./lost'); }\n"
      + "function compute(name: string) { return require(name); }\n"
      + "import alias = require('./lib');\n",
    "lib.ts": "export const f = 2;",
  });
  assert.deepEqual(rows.map(({ form, specifier, fixed_runtime_load }) => [form, specifier, fixed_runtime_load]), [
    ["require", "./lib", true], ["require", null, false], ["import_equals", "./lib", false],
  ]);
  assert.equal(rows[0].target.file, "lib.ts");
  assert.equal(rows[0].target.runtime_file, null);
  const shadow = gaps.find((gap) => gap.reason === "Unproven or shadowed require call");
  assert.equal(shadow.at.line, 2);
  const only = observe({ "app.ts": "export const loaded = require('./lib');", "lib.ts": "export const f = 2;" });
  assert.equal(only.rows[0].target.file, "lib.ts");
  const importedAlias = observe({
    "app.ts": "import { run as require } from './lib'; require('./lib');",
    "lib.ts": "export function run(module: string) {}",
  });
  assert.deepEqual(importedAlias.rows.map((row) => row.form), ["import"]);
  assert.deepEqual(importedAlias.gaps.map((gap) => gap.reason), ["Unproven or shadowed require call"]);
});

test("compiler package conditions and declaration files are evidence in their own right", () => {
  const { rows, gaps } = observe({
    "app.ts": "import type { T } from './types'; import './types'; import 'node:fs'; import 'pkg/run'; import 'pkg/private';",
    "types.d.ts": "export type T = number;",
    "node_modules/pkg/package.json": JSON.stringify({ name: "pkg", version: "1.0.0",
      exports: { "./run": "./run.d.ts" } }),
    "node_modules/pkg/run.d.ts": "export {};",
    "node_modules/pkg/private.d.ts": "export {};",
  }, { module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext });
  const declaration = { kind: "local", file: "types.d.ts", runtime_file: null, declaration_file: "types.d.ts" };
  assert.deepEqual(rows.map((row) => row.target), [
    declaration, declaration, { kind: "builtin", name: "node:fs" }, { kind: "external", package: "pkg" },
    { kind: "unresolved", reason: "Unresolved module: pkg/private" },
  ]);
  assert.equal(gaps.filter((gap) => gap.reason.includes("Runtime implementation unavailable")).length, 1);
});

test("compiler-only workspace aliases retain the runtime gap without the bundler premise", () => {
  const files = { "app.ts": "import { x } from '@app/lib';", "lib.ts": "export const x = 1;" };
  const compiler = { module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler,
    baseUrl: "/repo", paths: { "@app/*": ["*"] } };
  const defaultRun = observe(files, compiler);
  assert.equal(defaultRun.rows[0].target.file, "lib.ts");
  assert.equal(defaultRun.rows[0].target.runtime_file, null);
  assert.equal(defaultRun.gaps[0].reason, "Local alias runtime conditions are not proven: @app/lib");
  const bundlerRun = observe(files, compiler, true);
  assert.equal(bundlerRun.rows[0].target.runtime_file, "lib.ts");
  assert.deepEqual(bundlerRun.gaps, []);
  const fallbackFiles = { "app.ts": "import { x } from 'lib';", "lib.ts": files["lib.ts"] };
  const failedMapping = { ...compiler, paths: { "lib": ["missing"] } };
  const fallback = observe(fallbackFiles, failedMapping, true);
  assert.deepEqual(fallback.rows[0].target, { kind: "unresolved", reason: "Unresolved module: lib" });
  const baseOnly = observe(fallbackFiles, { ...compiler, paths: undefined }, true);
  assert.equal(baseOnly.rows[0].target.file, "lib.ts");
  assert.equal(baseOnly.rows[0].target.runtime_file, null);
  assert.equal(baseOnly.gaps[0].reason, "Local alias runtime conditions are not proven: lib");

  const outOfScope = observe(files, compiler, true, ["app.ts"]);
  assert.equal(outOfScope.rows[0].target.file, "lib.ts");
  assert.ok(outOfScope.gaps.some((gap) => gap.reason.includes("outside selected source scope")));
});

test("compiler-resolved triple-slash file and package references are type-only", () => {
  const { rows, gaps } = observe({
    "app.ts": '/// <reference types="jest" />\n/// <reference path="./types.d.ts" />\n'
      + '/// <reference types="missing" />\n/// <reference path="./missing.d.ts" />\n'
      + 'export {};\n/// <reference types="ignored" />\n',
    "types.d.ts": "declare type Local = number;",
    "node_modules/@types/jest/index.d.ts": "declare type Installed = string;",
  });
  assert.deepEqual(rows.map(({ form, type_only, target }) => [form, type_only, target]), [
    ["import_type", true, { kind: "external", package: "@types/jest" }],
    ["import_type", true, { kind: "local", file: "types.d.ts", runtime_file: null, declaration_file: "types.d.ts" }],
  ]);
  assert.deepEqual(gaps.map((gap) => gap.reason), [
    "Unresolved triple-slash types reference: missing",
    "Unobserved triple-slash reference: ./missing.d.ts",
  ]);
});

test("ambiguous star exports have an incomplete route even if the checker kept one name", () => {
  const { rows } = observe({
    "app.ts": "import { x } from './barrel';",
    "barrel.ts": "export * from './a'; export * from './b';",
    "a.ts": "export const x = 1;",
    "b.ts": "export const x = 2;",
  });
  assert.equal(rows[0].symbol, "x");
  assert.equal(rows[0].route_complete, false);
});

test("the compiler's recovered import node does not become an observed door", () => {
  const { rows } = observe({
    "app.ts": "import './lib';\nimport type {X} from './types",
    "lib.ts": "export {};",
    "types.ts": "export type X = string;",
  });
  assert.deepEqual(rows.map((row) => row.specifier), ["./lib"]);
});

test("installed closure follows compiler-resolved JS and retains the project import site", () => {
  const pkg = (name) => JSON.stringify({ name, version: "1.0.0", main: "index.js" });
  const files = {
    "app.ts": "import 'outer';\nimport 'safe';",
    "local.ts": "export {};",
    "node_modules/outer/package.json": pkg("outer"),
    "node_modules/outer/index.js": "import './absent'; import 'inner';",
    "node_modules/inner/package.json": pkg("inner"),
    "node_modules/inner/index.js": "require('../../local');",
    "node_modules/safe/package.json": pkg("safe"),
    "node_modules/safe/index.js": "import 'node:fs'; import './absent';",
    "node_modules/unrelated/index.js": "import '../../local';",
  };
  const { rows, gaps } = observe(files, { allowJs: true }, false, undefined, {});
  assert.deepEqual(rows.map((row) => row.target), [
    { kind: "external", package: "outer" }, { kind: "external", package: "safe" },
  ]);
  assert.equal(gaps.length, 1);
  assert.equal(gaps[0].at.file, "app.ts");
  assert.equal(gaps[0].at.line, 1);
  assert.equal(gaps[0].reason,
    "Installed package can reach project source: node_modules/outer/index.js through node_modules/inner/index.js: local.ts");
  const unread = observe(files, { allowJs: true }, false, undefined, { unread: "/repo/node_modules/inner/index.js" });
  assert.match(unread.gaps[0].reason, /inner\/index\.js: not read by the compiler/);
});

test("plain resource evidence uses the exact relative path only", () => {
  const { rows, gaps } = observe({
    "app.ts": "import './style.css'; import './missing.woff2'; import './data.json'; import 'style.css';",
    "style.css": "body {}",
    "data.json": "{}",
  }, { baseUrl: "/repo" });
  assert.deepEqual(rows[0].target, { kind: "external", package: "bundler:asset" });
  assert.deepEqual(gaps.map((gap) => gap.reason), [
    "Unresolved module: ./missing.woff2", "Unresolved module: ./data.json", "Unresolved module: style.css",
  ]);
});

test("verbatim inline type clauses also retain their emitted side effect", () => {
  const app = "import {type X} from './lib'; export {type X} from './lib'; "
    + "import type {X as Erased} from './lib';";
  const options = { module: ts.ModuleKind.ESNext, verbatimModuleSyntax: true };
  const emit = ts.transpileModule(app, { compilerOptions: options }).outputText;
  assert.match(emit, /import \{\} from '\.\/lib'/);
  assert.match(emit, /export \{\} from '\.\/lib'/);
  const files = { "app.ts": app, "lib.ts": "export type X = number;" };
  const verdict = (options) => observe(files, options).rows.map(({ form, symbol, type_only }) =>
    [form, symbol, type_only]);
  assert.deepEqual(verdict(options), [
    ["import", null, false], ["import", "X", true],
    ["reexport", null, false], ["reexport", "X", true],
    ["import", "X", true],
  ]);
  assert.deepEqual(verdict({ ...options, verbatimModuleSyntax: false }), [
    ["import", "X", true], ["reexport", "X", true], ["import", "X", true],
  ]);
});

test("linked workspace targets cannot become external installed dependencies", () => {
  const resolved = "/repo/node_modules/workspace/index.d.ts";
  const { rows, gaps } = observe({
    "app.ts": "import type {X} from 'workspace';",
    "node_modules/workspace/package.json": '{"name":"workspace","version":"1.0.0","types":"index.d.ts"}',
    "node_modules/workspace/index.d.ts": "export type X = number;",
  }, {}, false, undefined, {
    real: (file) => file === resolved ? "/repo/packages/workspace/index.d.ts" : file,
  });
  assert.equal(rows[0].target.kind, "unresolved");
  assert.deepEqual(gaps.map((gap) => gap.reason), [
    "Installed package links to workspace source: packages/workspace/index.d.ts",
  ]);
});

test("a global augmentation is not a module lookup in an installed declaration", () => {
  const { gaps } = observe({
    "app.ts": "import 'metadata';",
    "node_modules/metadata/package.json": '{"name":"metadata","types":"index.d.ts"}',
    "node_modules/metadata/index.d.ts": "export {}; declare global { interface Window { value: number } }",
  }, {}, false, undefined, {});
  assert.deepEqual(gaps, []);
});

test("a repaired import does not hide an intact sibling or an extensionless reference", () => {
  const { rows } = observe({
    "app.ts": '/// <reference path="./base" />\nimport {x as } from "./bad"; import "./ok";',
    "base.ts": "type A = string;",
    "bad.ts": "export const x = 1;",
    "ok.ts": "export {};",
  });
  assert.deepEqual(rows.map(row => [row.specifier, row.target.file]), [["./base", "base.ts"], ["./ok", "ok.ts"]]);
});

test("JSDoc imports use the owning comment and keep explicit import tags", () => {
  const name = "/repo/app.js";
  const text = '/** @type {import("old").T} */\n/** @type {import("current").T} */ let x;\n'
    + '/** @import {X} from "named" */ let y;';
  const options = { allowJs: true, noResolve: true, noLib: true };
  const host = ts.createCompilerHost(options);
  host.readFile = file => file === name ? text : undefined;
  const program = ts.createProgram([name], options, host);
  program.getTypeChecker();
  assert.deepEqual([...imports.references(ts, program.getSourceFile(name))].map(r => r.literal.text), ["current", "named"]);
});

test("missing resolution evidence cannot establish a runtime target or a completed lookup", () => {
  const evidence = require("./compiler.cjs");
  const host = ts.createCompilerHost({noLib:true});
  const program = ts.createProgram([], {noLib:true}, host);
  const source = ts.createSourceFile("entry.ts", "", ts.ScriptTarget.Latest);
  const context = {ts, program, host, source};
  const empty = { resolvedModule: undefined };
  assert.throws(() => evidence.affectedBy(empty, "/repo/lib/package.json"), evidence.UnsupportedCompiler);
  assert.throws(() => evidence.missingWithoutDiagnostic(empty, context), evidence.UnsupportedCompiler);
  const completed = { ...empty, affectingLocations: undefined, resolutionDiagnostics: undefined };
  assert.equal(evidence.affectedBy(completed, "/repo/lib/package.json"), false);
  assert.equal(evidence.missingWithoutDiagnostic(completed, context), true);
  assert.throws(() => evidence.installedPackage(ts, {
    isExternalLibraryImport: true, resolvedFileName: "/repo/node_modules/a/index.ts", extension: ts.Extension.Ts,
  }), evidence.UnsupportedCompiler);
});

test("the compiler resolves a same-file ambient package without a file lookup", () => {
  const { gaps } = observe({
    "app.ts": "import 'metadata';",
    "node_modules/metadata/index.d.ts": 'declare module "ambient" { export const x: string; }\n'
      + 'declare module "second" { import {x} from "ambient"; }',
  }, {}, false, undefined, {});
  assert.deepEqual(gaps, []);
});
