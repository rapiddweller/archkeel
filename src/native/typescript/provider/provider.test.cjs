// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

"use strict";

const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test } = require("node:test");

const scope = (roots, tests = []) => JSON.stringify({
  roots, tests, page_inputs:[], excluded:[],
});

const compiler = path.resolve(__dirname, "../../../../tools/browser-runtime/node_modules/typescript/lib/typescript.js");

test("compiler index uses selected roots, original settings, and unique declaration places", () => {
  const temp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-index-")));
  const root = path.join(temp, "repository");
  fs.mkdirSync(root);
  const write = (file, content) => fs.writeFileSync(path.join(root, file), content);
  write("tsconfig.json", JSON.stringify({ extends: "./base.json", exclude: ["**/*.ts"] }));
  write("base.json", JSON.stringify({ compilerOptions: { strict: true, moduleResolution: "node", noLib: true } }));
  write("package.json", JSON.stringify({ devDependencies: { "@jest/globals": "^29.4.3" } }));
  write("provider.ts", [
    "export function supplied(x: string): string;",
    "export function supplied(x: number): number;",
    "export function supplied(x: string | number) { return x; }",
    "export const arrow = () => 1;",
    "export class Factory {",
    "  constructor(public x: number) {}",
    "  static create = (x: number) => new Factory(x);",
    "}",
    "export const make = Factory.create;",
  ].join("\n"));
  write("barrel.ts", "export { supplied as actual, arrow, make } from './provider'; export type { arrow as viaType } from './provider';");
  write("unselected.ts", "export const unselected = () => 3;");
  write("cases.test.ts", [
    "import { test as check } from '@jest/globals';",
    "import { test } from 'node:test';",
    "import { actual, arrow, make } from './barrel';",
    "import { unselected } from './unselected';",
    "class Holder { method() { return arrow(); } }",
    "check('same.title', () => { const a = 'ä'; actual(a); });",
    "check('same.title', () => { actual(42); });",
    "test('simple test', () => { unselected(); });",
    "function local(check: any, actual: any) { check('fake', () => actual()); }",
    "const target = arrow; function alias() { return target(); }",
    "let mutable = () => 1; mutable = () => 2; function unbound() { return mutable(); }",
    "function chain() { return (() => () => 1)()(); }",
    "function build() { return make(42); }",
    "const impostor: typeof arrow = () => 2; function wrong() { impostor(); }",
    "function indirect(fn: typeof arrow) { fn(); }",
    "let replaced = arrow; function unknown() { replaced(); }",
    "class Empty {} function implicit() { return new Empty; }",
    "import type { arrow as erased } from './provider';",
    "const absent = erased; function invalid() { absent(); erased(); }",
    "import type * as names from './provider';",
    "import { viaType } from './barrel';",
    "function noRuntime() { names.arrow(); viaType(); }",
    "class Key { name = 'x'; constructor() {} }",
    "class Fault { constructor() {} }",
    "function wrap() { return { get error() { return new Fault(); } }; }",
    "function defineClass() { class Inner { [new Key().name](x = arrow()) {} child = new Key(); } return Inner; }",
  ].join("\n"));
  const files = path.join(temp, "files.json");
  fs.writeFileSync(files, scope(["provider.ts", "barrel.ts", "cases.test.ts"], ["provider.ts", "barrel.ts", "cases.test.ts"]));
  const observed = JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", path.join(root, "tsconfig.json"),
    "--code-index", "--compiler", compiler, "--scope", files,
  ], { encoding: "utf8" }));
  const result = observed.declarations;
  const places = new Map(result.symbols.map((row) => [JSON.stringify(row.declaration), row]));
  assert.equal(places.size, result.symbols.length);
  assert.deepEqual(result.gaps.filter((gap) => gap.cause === "tsconfig_error"), []);
  assert.ok(observed.scan.gaps.some((gap) => gap.reason === "Unresolved module: @jest/globals"));
  for (const file of ["base.json", "tsconfig.json", "package.json"]) {
    assert.ok(observed.inputs.some((input) => input.path === file), file);
  }
  assert.ok(result.symbols.every((row) => row.module !== "unselected.ts"));
  const tests = result.symbols.filter((row) => row.is_test);
  assert.equal(tests.length, 3);
  assert.equal(tests.filter((row) => row.name.startsWith("same%2Etitle [")).length, 2);
  assert.ok(tests.some((row) => row.name === "simple test"));
  const siteOf = (name) => result.calls.find((call) => call.expression === name);
  const bound = result.calls.filter((call) => call.expression === "actual" && call.target);
  assert.equal(bound.length, 2);
  for (const call of bound) {
    assert.equal(call.target.line, 3);
    assert.deepEqual(call.import_site, { file: "cases.test.ts", line: 3, column: 0, end_line: 3 });
    assert.ok(places.get(JSON.stringify(call.caller)).is_test);
  }
  const utf8Line = fs.readFileSync(path.join(root, "cases.test.ts"), "utf8").split("\n")[5];
  assert.equal(bound[0].site.column, Buffer.byteLength(utf8Line.slice(0, utf8Line.indexOf("actual(") + "actual".length)));
  const method = places.get(JSON.stringify(siteOf("arrow").caller));
  assert.equal(method.kind, "method");
  assert.equal(places.get(JSON.stringify(method.parent)).kind, "class");
  assert.equal(siteOf("unselected").target, null);
  assert.equal(places.get(JSON.stringify(siteOf("target").target)).name, "arrow");
  const factory = places.get(JSON.stringify(siteOf("make").target));
  assert.equal(factory.name, "create");
  assert.equal(factory.is_static, true);
  assert.equal(factory.declaration.line, 7);
  const owner = places.get(JSON.stringify(factory.parent));
  assert.equal(owner.name, "Factory");
  assert.deepEqual(owner.fields, []);
  const creation = siteOf("Factory");
  assert.deepEqual(creation.caller, factory.declaration);
  const ctor = places.get(JSON.stringify(creation.target));
  assert.equal(ctor.name, "constructor");
  assert.deepEqual(ctor.parent, factory.parent);
  for (const expression of ["impostor", "fn", "replaced", "Empty", "absent", "erased", "names.arrow", "viaType"]) {
    assert.equal(siteOf(expression).target, null, expression);
  }
  assert.equal(Object.hasOwn(siteOf("target"), "import_site"), false);
  assert.equal(siteOf("mutable").target, null);
  assert.deepEqual(result.calls.filter((call) => call.expression === "Key")
    .map((call) => places.get(JSON.stringify(call.caller)).name), ["defineClass"]);
  const getter = places.get(JSON.stringify(siteOf("Fault").caller));
  assert.match(getter.name, /^get error \[\d+:\d+\]$/);
  assert.equal(places.get(JSON.stringify(siteOf("Fault").target)).name, "constructor");
  const defaultCall = result.calls.find((call) => call.expression === "arrow" && call.site.line > 12);
  assert.equal(places.get(JSON.stringify(defaultCall.caller)).name, "[new Key()%2Ename]");
  const chain = result.calls.filter((call) => call.expression.startsWith("(() =>"));
  assert.equal(chain.length, 2);
  assert.notDeepEqual(chain[0].site, chain[1].site);
});

test("compiler index refuses a selected path outside the snapshot", () => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-index-")));
  fs.writeFileSync(path.join(root, "tsconfig.json"), "{}");
  fs.writeFileSync(path.join(root, "files.json"), scope(["."],["../outside.ts"]));
  assert.throws(() => execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", path.join(root, "tsconfig.json"),
    "--code-index", "--compiler", compiler, "--scope", path.join(root, "files.json"),
  ], { encoding: "utf8" }), (error) => {
    assert.ok(error instanceof Error && "status" in error && "stdout" in error && typeof error.stdout === "string");
    assert.equal(error.status, 2);
    assert.match(JSON.parse(error.stdout).error, /index_input/);
    return true;
  });
});

test("a broken config publishes no partial index", () => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-index-")));
  fs.writeFileSync(path.join(root, "tsconfig.json"), '{"extends":"./absent.json"}');
  fs.writeFileSync(path.join(root, "index.ts"), "export function example() {}");
  fs.writeFileSync(path.join(root, "files.json"), scope(["."]));
  const result = JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", path.join(root, "tsconfig.json"),
    "--code-index", "--compiler", compiler, "--scope", path.join(root, "files.json"),
  ], { encoding: "utf8" }));
  assert.match(result.error, /tsconfig_error/);
  assert.equal(result.status, "failure");
  assert.equal(Object.hasOwn(result, "declarations"), false);
});

test("selected verification keeps written visibility, types and honest member inventories", () => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-verify-")));
  fs.writeFileSync(path.join(root, "tsconfig.json"), '{"files":["api.ts"]}');
  const outer = path.join(root, "node_modules/outer");
  const inner = path.join(outer, "node_modules/@scope/inner");
  fs.mkdirSync(inner, {recursive:true});
  fs.writeFileSync(path.join(outer, "index.d.ts"), 'export { Nested } from "@scope/inner";');
  fs.writeFileSync(path.join(inner, "index.d.ts"), "export interface Nested {}");
  fs.writeFileSync(path.join(root, "api.ts"), [
    'import type { Nested } from "outer";',
    'export interface UsesNested { field: Nested; }',
    'export enum Role { Admin = "admin", Guest = "guest" }',
    "export interface Item { id: string; }",
    "interface Hidden { inner?: number; }",
    'export const VERSION: string = "v1";',
    "function local(): number { return 1; }",
    "export class Service {",
    "  private secret: string;",
    "  constructor(secret: string) { this.secret = secret; }",
    "  static value(): number { return local(); }",
    "  protected hidden(): void {}",
    "}",
    "export class Wrapped { constructor(private value: number) {} }",
    "export class Inherited extends Service {}",
    "export class Getter { get visible(): number { return 1; } }",
    "declare function seal(target: typeof Decorated): void;",
    "@seal export class Decorated { name: string = ''; }",
  ].join("\n"));
  fs.writeFileSync(path.join(root, "files.json"), scope(["."]));
  const result = JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", path.join(root, "tsconfig.json"),
    "--verification", "--compiler", compiler, "--scope", path.join(root, "files.json"),
  ], { encoding: "utf8" })).declarations;
  assert.equal(Object.hasOwn(result, "calls"), false);
  assert.ok(result.gaps.every((gap) => gap.cause !== "tsconfig_error"));
  const rows = new Map(result.symbols.map((row) => [row.name, row]));
  assert.deepEqual(rows.get("Role").fields.map((member) => member.name), ["Admin", "Guest"]);
  assert.equal(rows.get("Role").fields_complete, true);
  assert.deepEqual(rows.get("UsesNested").fields[0].shape.binding, {
    binding: "imported", target: "@scope/inner#Nested",
  });
  assert.equal(rows.get("VERSION").written, "string");
  assert.equal(rows.get("local").exported, false);
  assert.equal(rows.get("Hidden").visibility, "private");
  assert.equal(rows.get("Item").fields_complete, true);
  const service = rows.get("Service");
  assert.equal(service.fields_complete, true);
  assert.equal(service.methods_complete, true);
  assert.equal(service.fields[0].visibility, "private");
  assert.equal(service.fields[0].written, "string");
  const ctor = result.symbols.find((row) => row.name === "constructor" && row.parent.line === service.declaration.line);
  assert.equal(ctor.kind, "method");
  assert.equal(ctor.returns.written, null);
  const method = rows.get("value");
  assert.equal(method.exported, true);
  assert.equal(method.is_static, true);
  assert.deepEqual(method.parent, service.declaration);
  assert.equal(rows.get("hidden").visibility, "protected");
  assert.equal(rows.get("hidden").exported, false);
  for (const name of ["Wrapped", "Inherited", "Getter", "Decorated"]) {
    assert.equal(rows.get(name).fields_complete, false, name);
    assert.equal(rows.get(name).methods_complete, false, name);
  }
});

test("the compiler owns inherited paths, source closure and excluded test roots", (t) => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-scope-")));
  t.after(() => fs.rmSync(root, {recursive: true, force: true}));
  const write = (p, value) => fs.writeFileSync(path.join(root,p), value);
  write("base.json", JSON.stringify({compilerOptions:{noLib:true, paths:{"@model":["./model.ts"]}}}));
  write("tsconfig.json", JSON.stringify({extends:"./base.json", files:["main.ts"]}));
  write("main.ts", "import {value} from '@model'; export const x = value;");
  write("model.ts", "export const value = 42;");
  write("case.spec.ts", "import {x} from './main'; export function verify(){ return x; }");
  write("scope.json", scope(["."],["case.spec.ts"]));
  const result = JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", path.join(root, "tsconfig.json"),
    "--code-index", "--compiler", compiler, "--scope", path.join(root, "scope.json"),
  ], { encoding:"utf8" }));
  assert.deepEqual(result.scan.files.map(f => f.path).sort(), ["case.spec.ts","main.ts","model.ts"]);
  const edge = result.scan.files.find(f => f.path === "main.ts").imports[0];
  assert.equal(edge.target.file, "model.ts");
  assert.equal(edge.symbol, "value");
  assert.ok(result.inputs.some(input => input.path === "base.json"));
  assert.ok(result.declarations.symbols.some(sym => sym.name === "verify"));
});

test("JSON roots are measured without publishing code", (t) => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-json-")));
  t.after(() => fs.rmSync(root, {recursive:true, force:true}));
  const write = (p, value) => fs.writeFileSync(path.join(root,p), value);
  write("tsconfig.json", JSON.stringify({compilerOptions:{resolveJsonModule:true, noLib:true,
    moduleResolution:"node"}, files:["model.ts","schema.json"]}));
  write("schema.json", '{"version":1}');
  write("model.ts", "export const x = 1;");
  write("scope.json", scope(["."]));
  const result = JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", path.join(root, "tsconfig.json"),
    "--verification", "--compiler", compiler, "--scope", path.join(root, "scope.json"),
  ], { encoding:"utf8" }));
  assert.equal(result.status, "success", result.error);
  assert.deepEqual(result.scan.files.map(f => f.path), ["model.ts"]);
  assert.ok(result.inputs.some(input => input.path === "schema.json"));

});

test("a compiler without subtree error evidence refuses the scan without publishing facts", (t) => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-ts-api-")));
  t.after(() => fs.rmSync(root, {recursive: true, force: true}));
  const file = (name) => path.join(root, name);
  fs.writeFileSync(file("tsconfig.json"), '{"compilerOptions":{"noLib":true}}');
  fs.writeFileSync(file("files.json"), scope(["."]));
  fs.writeFileSync(file("entry.ts"), 'import "./other"; export function f() {}');
  fs.writeFileSync(file("other.ts"), "export {};");
  fs.writeFileSync(file("typescript.js"), `module.exports = {...require(${JSON.stringify(compiler)}), containsParseError: undefined};`);
  const result = JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", file("tsconfig.json"),
    "--code-index", "--compiler", file("typescript.js"), "--scope", file("files.json"),
  ], { encoding: "utf8" }));
  assert.equal(result.status, "failure");
  assert.match(result.error, /unsupported_compiler: .*containsParseError/);
  assert.equal(result.declarations, undefined);
  assert.equal(result.scan, undefined);
});

test("Vitest globals require compiler evidence and respect local shadowing", (t) => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "archkeel-vitest-")));
  t.after(() => fs.rmSync(root, {recursive:true, force:true}));
  const config = path.join(root, "tsconfig.json");
  const files = path.join(root, "scope.json");
  fs.writeFileSync(config, JSON.stringify({compilerOptions:{types:["vitest/globals"], noLib:true}}));
  fs.writeFileSync(files, scope(["src"], ["src/tag.spec.ts"]));
  fs.mkdirSync(path.join(root, "src"));
  fs.writeFileSync(path.join(root, "src/tag.spec.ts"), [
    "it('visible', () => 1);",
    "function local(it: any) { it('shadow', () => 2); }",
    "function test(a: string, b: any) {}",
    "test('local', () => 3);",
  ].join("\n"));
  const run = () => JSON.parse(execFileSync(process.execPath, [
    path.join(__dirname, "provider.cjs"), "--root", root, "--tsconfig", config,
    "--code-index", "--compiler", compiler, "--scope", files,
  ], {encoding:"utf8"}));
  const missing = run();
  assert.ok(missing.scan.gaps.some(g => g.reason === "Unresolved Vitest global: it" && g.at.line === 1));
  assert.ok(!missing.declarations.symbols.some(row => row.is_test));
  const pkg = path.join(root, "node_modules/vitest");
  fs.mkdirSync(pkg, {recursive:true});
  fs.writeFileSync(path.join(pkg, "globals.d.ts"), "declare const it: (s: string, f: () => void) => void;");
  const loaded = run();
  assert.deepEqual(loaded.declarations.symbols.filter(row => row.is_test).map(row => row.name), ["visible"]);
});
