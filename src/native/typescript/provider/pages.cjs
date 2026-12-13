// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

"use strict";
/** @import * as TS from "typescript" */
const path = require("node:path");
const runtime = require("./runtime.cjs");
const imports = require("./imports.cjs");

const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
function utf8(bytes) {
  try { return decoder.decode(bytes); } catch { return undefined; }
}

function within(root, file) {
  const rel = path.relative(root, file);
  return rel !== ".." && !rel.startsWith(".." + path.sep) && !path.isAbsolute(rel);
}

/** @param {{ts:typeof TS, relative:(file:string)=>string}} ctx */
function inspect({ ts, relative }, file, text, page) {
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true);
  const options = { noLib: true, noResolve: true, allowJs: true, types: [] };
  const host = ts.createCompilerHost(options);
  host.getSourceFile = (name) => name === file ? source : undefined;
  host.fileExists = (name) => name === file;
  host.readFile = (name) => name === file ? text : undefined;
  host.directoryExists = () => false;
  const program = ts.createProgram([file], options, host);
  const observed = runtime({ ts, checker: program.getTypeChecker(), source, relative, page });
  if (!observed.valid) return null;
  const routes = [];
  if (!page.ranges) for (const { form, node, literal, type_only } of imports.references(ts, source)) {
    if (type_only) continue;
    const url = form !== "require" && form !== "import_equals" && literal && ts.isStringLiteralLike(literal)
      ? literal.text : null;
    routes.push({ url, line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1 });
  }
  return { effects: observed.effects, routes };
}

function byteWrites(effects, text, offset, lineOffset) {
  const positions = new Map();
  for (const { operation } of effects) {
    positions.set(operation.start, 0);
    positions.set(operation.end, 0);
  }
  let units = 0;
  let bytes = 0;
  for (const at of [...positions.keys()].sort((a, b) => a - b)) {
    bytes += Buffer.byteLength(text.slice(units, at));
    positions.set(at, bytes);
    units = at;
  }
  return effects.map(({ operation, exact }) => ({
    position: [offset, positions.get(operation.start), positions.get(operation.end)],
    line: operation.place.line + lineOffset,
    operation: exact ? operation : null,
  }));
}

function routeOf(root, from, url, viaImport) {
  // URL loading is exact. Node resolution, TypeScript extensions and import maps do not prove a browser target.
  if (!url || url.startsWith("/") || url.split("/").includes("") || /[^\x21-\x7e]|[:\\%?#&]/.test(url)) return null;
  if (viaImport && !url.startsWith("./") && !url.startsWith("../")) return null;
  const file = path.resolve(path.dirname(from), url);
  return within(root, file) ? file : null;
}

function declaredAssembly(ctx, pages, loaded) {
  const { root, scope, files, readBytes, real, relative, sha256 } = ctx;
  /** @type {typeof TS} */
  const ts = ctx.ts;
  if (!scope.assembly) return null;
  const selected = new Set(files.map((file) => relative(file.fileName)));
  const fragments = Object.create(null);
  const fragment = (name) => ({ standalone: loaded.has(real(path.resolve(root, name))), effects: [] });
  function result(complete) {
    if (!complete) for (const name of selected) fragments[name] = fragment(name);
    return { complete, fragments };
  }
  const { page, manifest: manifestPath } = scope.assembly;
  const input = pages.get(page);
  if (!input?.assembly || !input.bytes || input.state.admission_incomplete || selected.has(page)) return result(false);
  const manifestFile = path.resolve(root, manifestPath);
  const manifestBytes = readBytes(manifestFile);
  if (!manifestBytes || sha256(manifestBytes) !== input.assembly.digest) return result(false);
  const { artifact, prefix, separator, suffix, parts } = input.assembly.manifest;
  const artifactFile = path.resolve(root, artifact);
  const pageFile = path.resolve(root, page);
  const identities = new Set([real(pageFile), real(manifestFile), real(artifactFile)]);
  if (identities.size !== 3 || identities.has(undefined)) return result(false);
  const bytes = readBytes(artifactFile);
  if (!bytes) return result(false);
  const text = utf8(bytes);
  if (text === undefined || /[\r\0]|<\/script|<!--/i.test(text) || input.bytes.includes(0)) return result(false);
  const exact = input.state.loads.filter(({ kind, module, body }) => kind === "inline" && !module
    && input.bytes.subarray(body.start, body.end).equals(bytes));
  if (exact.length !== 1 || !text.startsWith(prefix)) return result(false);
  const ranges = [];
  const partIdentities = new Set();
  let next = prefix.length;
  for (const name of parts) {
    if (!selected.has(name) || name === artifact || name === page) return result(false);
    const file = path.resolve(root, name);
    const identity = real(file);
    if (!identity || identities.has(identity)) return result(false);
    identities.add(identity);
    partIdentities.add(identity);
    const bytes = readBytes(file);
    const part = bytes && utf8(bytes);
    if (part === undefined) return result(false);
    if (ranges.length) {
      if (!text.startsWith(separator, next)) return result(false);
      next += separator.length;
    }
    if (!text.startsWith(part, next)) return result(false);
    ranges.push({ begin: next, end: next + part.length, name, map: ts.createSourceMapSource(name, part) });
    next += part.length;
    fragments[name] = fragment(name);
  }
  if (text.slice(next) !== suffix) return result(false);
  for (const name of selected) if (!fragments[name] && partIdentities.has(real(path.resolve(root, name)))) {
    fragments[name] = fragment(name);
  }
  const observed = inspect(ctx, artifactFile, text, { module: false, ranges: ranges.map(({ begin, end }) => [begin, end]) });
  if (!observed) return result(false);
  const byPosition = [...observed.effects].sort((a, b) => a.operation.start - b.operation.start);
  let index = 0;
  for (const effect of byPosition) {
    const { start, end } = effect.operation;
    while (index < ranges.length && start >= ranges[index].end) index++;
    const range = ranges[index];
    if (!range || start < range.begin || start >= end || end > range.end) return result(false);
    const { name, map, begin } = range;
    const pos = map.getLineAndCharacterOfPosition(start - begin);
    const place = { file: name, line: pos.line + 1, column: pos.character + 1,
      end_line: map.getLineAndCharacterOfPosition(end - begin).line + 1, excerpt: effect.operation.place.excerpt };
    fragments[name].effects.push({ ...effect, operation: { ...effect.operation, place, start: start - begin, end: end - begin } });
  }
  return result(true);
}

module.exports = function pages(ctx) {
  const { root, scope, readBytes, real, relative, sha256, gap } = ctx;
  const loads = [];
  const loaded = new Set();
  const inspected = new Map();
  const admissible = new Map();
  const roots = scope.roots.map((rootPath) => real(path.resolve(root, rootPath)));
  for (const input of scope.page_inputs) {
    const page = input.path;
    const pageFile = path.resolve(root, page);
    const unresolved = (reason) => ({ kind: "unresolved", reason });
    const push = (source, line, url, target) => loads.push({ page, source, line, url, target });
    const { state } = input;
    const bytes = readBytes(pageFile);
    if (!bytes || state.status === "unreadable" || sha256(bytes) !== input.digest) {
      push(page, 1, null, unresolved("cannot read the verified HTML page"));
      continue;
    }
    if (state.status === "undecodable") {
      push(page, 1, null, unresolved("cannot decode the HTML page as UTF-8"));
      continue;
    }
    if (state.status === "svg") {
      if (state.other_code) gap("unread", `Source file under the scan roots is a code form that the collector does not read: ${page}: scripts of SVG images`);
      continue;
    }
    admissible.set(page, { ...input, bytes });
    const pending = [];
    const visited = new Map();
    const addRoutes = (source, offset, routes) => {
      for (const { line, url } of routes) pending.push({ source, line: line + offset, url, module: true, viaImport: true });
    };
    for (const line of state.gaps) push(page, line, null, unresolved("uncertain HTML script context"));
    for (const entry of state.loads) {
      const { kind, module, line } = entry;
      if (kind === "url") {
        pending.push({ source: page, line, url: entry.url, module, viaImport: false });
        continue;
      }
      const { body, prefix_lines, offset } = entry;
      const code = "\n".repeat(prefix_lines) + utf8(bytes.subarray(body.start, body.end));
      const inline = inspect({ ...ctx, relative: () => page }, pageFile + ".js", code, { module });
      if (!inline) push(page, line, null, unresolved("cannot parse the inline script"));
      else {
        addRoutes(page, line - 1, inline.routes);
        push(page, line, null, { kind: "inline", writes: byteWrites(inline.effects, code, offset, line - 1) });
      }
    }
    if (state.other_code) push(page, 1, null, unresolved("the HTML page can run code outside script elements"));
    while (pending.length) {
      const { source, line, url, module, viaImport } = pending.pop();
      const file = !(state.base_uncertain || viaImport && state.import_map)
        && routeOf(root, path.resolve(root, source), url, viaImport);
      if (!file) {
        push(source, line, url, unresolved("cannot map the script URL to a static file"));
        continue;
      }
      const identity = real(file);
      if (!identity || !within(root, identity) || roots.some((dir) => !dir)) {
        push(source, line, url, unresolved("cannot resolve the script or scan root identity"));
        continue;
      }
      const name = relative(file);
      const key = JSON.stringify([name, module]);
      if (visited.has(key)) {
        push(source, line, url, visited.get(key));
        continue;
      }
      if (!inspected.has(key)) {
        const bytes = readBytes(file);
        const code = bytes && utf8(bytes);
        const parsed = code === undefined ? null : inspect(ctx, file, code, { module });
        inspected.set(key, parsed ? { ...parsed, code } : {
          reason: bytes ? "cannot parse the script at its static URL" : "cannot read the script at its static URL",
        });
      }
      const parsed = inspected.get(key);
      if (parsed.reason) {
        push(source, line, url, unresolved(parsed.reason));
        continue;
      }
      loaded.add(identity);
      addRoutes(name, 0, parsed.routes);
      const writes = roots.some((dir) => within(dir, identity)) ? [] : byteWrites(parsed.effects, parsed.code, 0, 0);
      const target = { kind: "file", path: name, identity: relative(identity), writes };
      visited.set(key, target);
      push(source, line, url, target);
    }
  }
  return { loads, assembly: declaredAssembly(ctx, admissible, loaded) };
};
