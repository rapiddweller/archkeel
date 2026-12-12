// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The declaration provider of a TypeScript project (AD-3420).
//
// Usage: node provider.cjs --tsconfig <path> --root <dir> [--diagnostics]
//
// It loads the `typescript` package of the PROJECT (resolved from the directory of the tsconfig with
// the rules of Node), reads the project, and writes ONE JSON document to stdout: the provenance, the
// digest of each measured input, the exported declarations with written types as Facts TypeShape
// trees, and gaps. It runs no project code. It states what the source writes. A type that the
// compiler gives and the source does not write is recorded apart, as `inferred`, and never as `written`.
// A fact that the compiler cannot prove becomes a gap. This script invents nothing.
"use strict";
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const { createRequire } = require("module");

const args = process.argv.slice(2);
const option = (name) => { const i = args.indexOf(name); return i < 0 ? null : args[i + 1]; };
const tsconfigPath = option("--tsconfig") && path.resolve(option("--tsconfig"));
const root = option("--root") && fs.realpathSync(path.resolve(option("--root")));
const wantDiagnostics = args.includes("--diagnostics");
const sha256 = (data) => crypto.createHash("sha256").update(data).digest("hex");
const out = { schema: "archkeel-typescript-declarations-1", provider: null, inputs: [], symbols: [], gaps: [] };
// A pipe takes the output in chunks: write all of it before the process exits.
const writeAll = (text) => {
  const buffer = Buffer.from(text);
  for (let offset = 0; offset < buffer.length;) {
    try { offset += fs.writeSync(1, buffer, offset); } catch (error) { if (error.code !== "EAGAIN") throw error; }
  }
};
const finish = (code) => { writeAll(JSON.stringify(out)); process.exit(code); };
const gap = (cause, reason, at) => out.gaps.push({ cause, reason, ...(at ? { at } : {}) });

if (!tsconfigPath || !root) { gap("usage", "node provider.cjs --tsconfig <path> --root <dir>"); finish(2); }

// The compiler is the one of the project: a `node_modules/typescript` of the folder of the tsconfig
// or of a folder above it. Node also searches global folders; a compiler found only there is not
// part of the snapshot key (`core_explorer_identity.py`), so it is refused (AD-3420).
const compilerOf = (folder) => {
  const found = createRequire(path.join(folder, "noop.js")).resolve("typescript/package.json");
  for (let dir = folder; ; dir = path.dirname(dir)) {
    const candidate = path.join(dir, "node_modules", "typescript", "package.json");
    if (fs.existsSync(candidate) && fs.realpathSync(candidate) === found) return found;
    if (path.dirname(dir) === dir) throw new Error("global");
  }
};
let ts;
try {
  const folder = path.dirname(tsconfigPath);
  compilerOf(folder);
  ts = createRequire(path.join(folder, "noop.js"))("typescript");
} catch (error) {
  gap("typescript_not_found", `the project has no typescript package in a node_modules folder at or above ${path.dirname(tsconfigPath)}`);
  finish(0);
}
let tsconfigBytes;
try {
  tsconfigBytes = fs.readFileSync(tsconfigPath);
} catch (error) {
  gap("tsconfig_unreadable", `${path.relative(root, tsconfigPath)}: ${error.code || error.message}`);
  finish(0);
}
out.provider = {
  typescript: ts.version, node: process.version,
  script_sha256: sha256(fs.readFileSync(__filename)),
  tsconfig: path.relative(root, tsconfigPath), tsconfig_sha256: sha256(tsconfigBytes),
};

const config = ts.readConfigFile(tsconfigPath, ts.sys.readFile);
if (config.error) { gap("tsconfig_unreadable", ts.flattenDiagnosticMessageText(config.error.messageText, "\n")); finish(0); }
const parsed = ts.parseJsonConfigFileContent(config.config, ts.sys, path.dirname(tsconfigPath));
// A configuration that fails to load (a missing `extends`, an unknown option, no input file) leaves
// the compiler on fallback settings. Facts of such a run are not those of the project: each error is
// a gap and NO symbol is published (AD-3420).
for (const error of parsed.errors) {
  gap("tsconfig_error", `TS${error.code}: ${ts.flattenDiagnosticMessageText(error.messageText, "\n")}`);
}
if (parsed.errors.length) finish(0);
// The digest of a measured input is taken from the bytes that the compiler parsed, in the same
// read: a file that changes after the read cannot give new bytes with an old text (AD-3420).
const digests = new Map();
// The decoding of `ts.sys.readFile`: a UTF-16 byte-order mark in either order, else UTF-8.
const decode = (buffer) => {
  if (buffer[0] === 0xff && buffer[1] === 0xfe) return buffer.toString("utf16le").replace(/^\ufeff/, "");
  if (buffer[0] === 0xfe && buffer[1] === 0xff) {
    const swapped = Buffer.from(buffer.subarray(0, buffer.length - (buffer.length % 2))).swap16();
    return swapped.toString("utf16le").replace(/^\ufeff/, "");
  }
  return buffer.toString("utf8").replace(/^\ufeff/, "");
};
const host = ts.createCompilerHost({ ...parsed.options, noEmit: true });
host.readFile = (file) => {
  let buffer;
  try { buffer = fs.readFileSync(file); } catch { return undefined; }
  digests.set(path.resolve(file), sha256(buffer));
  return decode(buffer);
};
const program = ts.createProgram(parsed.fileNames, { ...parsed.options, noEmit: true }, host);
const checker = program.getTypeChecker();

const rel = (file) => path.relative(root, file).split(path.sep).join("/");
const inProject = (file) => file.startsWith(root + path.sep) && !file.includes(`${path.sep}node_modules${path.sep}`);
const files = program.getSourceFiles().filter((sf) => inProject(sf.fileName));
for (const sf of files) {
  const digest = digests.get(path.resolve(sf.fileName));
  if (digest) out.inputs.push({ path: rel(sf.fileName), sha256: digest });
  else gap("input_not_read", `the compiler gave no bytes for ${rel(sf.fileName)}`, { file: rel(sf.fileName), line: 1 });
}

if (wantDiagnostics) {
  const counts = {};
  for (const d of ts.getPreEmitDiagnostics(program)) counts[`TS${d.code}`] = (counts[`TS${d.code}`] || 0) + 1;
  out.provider.diagnostics = counts;
}

const lineOf = (node) => {
  const sf = node.getSourceFile();
  return { file: rel(sf.fileName), line: sf.getLineAndCharacterOfPosition(node.getStart()).line + 1 };
};
const isError = (type) => (type.flags & ts.TypeFlags.Any) !== 0 && type.intrinsicName === "error";
const KEYWORDS = new Map([
  [ts.SyntaxKind.StringKeyword, "string"], [ts.SyntaxKind.NumberKeyword, "number"], [ts.SyntaxKind.BooleanKeyword, "boolean"],
  [ts.SyntaxKind.BigIntKeyword, "bigint"], [ts.SyntaxKind.SymbolKeyword, "symbol"], [ts.SyntaxKind.ObjectKeyword, "object"],
]);

// Where the compiler says that a name is declared: the identity of a type reference.
function bindingOf(node) {
  let symbol = checker.getSymbolAtLocation(node);
  if (!symbol) return { binding: "unproven", cause: "unbound" };
  if (symbol.flags & ts.SymbolFlags.Alias) symbol = checker.getAliasedSymbol(symbol);
  const declaration = (symbol.declarations || [])[0];
  if (!declaration) return { binding: "unproven", cause: "missing_compiler_evidence" };
  if (symbol.flags & ts.SymbolFlags.TypeParameter) return { binding: "unproven", cause: "generic_parameter" };
  const file = declaration.getSourceFile().fileName;
  const name = symbol.getName();
  if (inProject(file)) return { binding: "defined", target: `${rel(file)}#${name}`, definition: lineOf(declaration) };
  const m = /node_modules\/((?:@[^/]+\/)?[^/]+)\/(?:.*\/)?/.exec(file.split(path.sep).join("/"));
  if (program.isSourceFileDefaultLibrary(declaration.getSourceFile())) return { binding: "builtin", target: name };
  if (m) return { binding: "imported", target: `${m[1]}#${name}` };
  return { binding: "unproven", cause: "missing_definition" };
}

// A written type node as a Facts TypeShape tree. Every form that is not read is `unsupported_form`.
function shapeOf(node, depth = 0) {
  const text = node.getText();
  if (depth > 24) return { shape: "named", text, binding: { binding: "unproven", cause: "unsupported_form" } };
  const k = node.kind;
  if (KEYWORDS.has(k)) return { shape: "primitive", text, name: KEYWORDS.get(k) };
  if (k === ts.SyntaxKind.AnyKeyword || k === ts.SyntaxKind.UnknownKeyword) return { shape: "dynamic", text, name: text };
  if (k === ts.SyntaxKind.VoidKeyword || k === ts.SyntaxKind.UndefinedKeyword || k === ts.SyntaxKind.NeverKeyword) return { shape: "nothing" };
  if (k === ts.SyntaxKind.LiteralType) {
    return node.literal.kind === ts.SyntaxKind.NullKeyword ? { shape: "nothing" } : { shape: "literal", text, plain: true };
  }
  if (k === ts.SyntaxKind.ParenthesizedType) return shapeOf(node.type, depth + 1);
  if (k === ts.SyntaxKind.UnionType) return { shape: "union", text, arms: node.types.map((t) => shapeOf(t, depth + 1)) };
  if (k === ts.SyntaxKind.ArrayType) {
    return { shape: "collection", text, family: "sequence", name: "Array", args: [shapeOf(node.elementType, depth + 1)], open_end: false };
  }
  if (k === ts.SyntaxKind.TypeReference) {
    const head = { shape: "named", text: node.typeName.getText(), binding: bindingOf(node.typeName) };
    if (!node.typeArguments || node.typeArguments.length === 0) return { ...head, text };
    return { shape: "applied", text, head, args: node.typeArguments.map((t) => shapeOf(t, depth + 1)) };
  }
  return { shape: "named", text, binding: { binding: "unproven", cause: "unsupported_form" } };
}

function parameterOf(parameter) {
  const written = parameter.type ? parameter.type.getText() : null;
  const record = {
    name: parameter.name.getText(), written, optional: !!parameter.questionToken, rest: !!parameter.dotDotDotToken,
    default: parameter.initializer ? parameter.initializer.getText() : null, shape: parameter.type ? shapeOf(parameter.type) : null,
  };
  if (!written) gap("parameter_type_not_written", `parameter ${record.name} has no written type`, lineOf(parameter));
  return record;
}

function operationOf(name, fn, kind, exportedAs) {
  const signature = checker.getSignatureFromDeclaration(fn);
  const record = {
    kind, name: exportedAs, declared_name: name, declaration: lineOf(fn),
    async: !!(ts.getCombinedModifierFlags(fn) & ts.ModifierFlags.Async),
    generic: (fn.typeParameters || []).map((p) => p.name.text),
    parameters: fn.parameters.map(parameterOf),
    returns: { written: fn.type ? fn.type.getText() : null, shape: fn.type ? shapeOf(fn.type) : null, inferred: null },
  };
  if (!fn.type) {
    // The compiler gives a type that the source does not write. It is recorded as inferred.
    const type = signature ? checker.getReturnTypeOfSignature(signature) : null;
    if (type && !isError(type)) record.returns.inferred = checker.typeToString(type, undefined, ts.TypeFormatFlags.NoTruncation);
    else gap("return_type_unresolved", `the return type of ${exportedAs} cannot be given`, record.declaration);
  }
  return record;
}

function declarationOf(symbol, exportedAs) {
  const out_ = [];
  // The public surface of an overloaded function is its overload signatures; the implementation
  // signature (the one with a body) is not callable from outside.
  const declared = symbol.declarations || [];
  const overloaded = declared.some((d) => ts.isFunctionDeclaration(d) && !d.body);
  for (const d of declared) {
    if (ts.isFunctionDeclaration(d) && overloaded && d.body) continue;
    if (ts.isFunctionDeclaration(d)) out_.push(operationOf(symbol.getName(), d, "function", exportedAs));
    else if (ts.isVariableDeclaration(d) && d.initializer && (ts.isArrowFunction(d.initializer) || ts.isFunctionExpression(d.initializer))) {
      out_.push(operationOf(symbol.getName(), d.initializer, "function", exportedAs));
    } else if (ts.isInterfaceDeclaration(d)) {
      out_.push({
        kind: "interface", name: exportedAs, declared_name: symbol.getName(), declaration: lineOf(d),
        generic: (d.typeParameters || []).map((p) => p.name.text),
        extends: (d.heritageClauses || []).flatMap((h) => h.types.map((t) => shapeOf(t))),
        fields: d.members.filter(ts.isPropertySignature).map((m) => ({
          name: m.name.getText(), written: m.type ? m.type.getText() : null, optional: !!m.questionToken,
          shape: m.type ? shapeOf(m.type) : null, declaration: lineOf(m),
        })),
      });
    } else if (ts.isTypeAliasDeclaration(d)) {
      out_.push({ kind: "type_alias", name: exportedAs, declared_name: symbol.getName(), declaration: lineOf(d), written: d.type.getText(), shape: shapeOf(d.type) });
    } else if (ts.isClassDeclaration(d)) out_.push({ kind: "class", name: exportedAs, declared_name: symbol.getName(), declaration: lineOf(d) });
    else if (ts.isEnumDeclaration(d)) out_.push({ kind: "enum", name: exportedAs, declared_name: symbol.getName(), declaration: lineOf(d) });
    else if (ts.isVariableDeclaration(d)) out_.push({ kind: "const", name: exportedAs, declared_name: symbol.getName(), declaration: lineOf(d), written: d.type ? d.type.getText() : null });
  }
  return out_;
}

const starred = new Set();
for (const sf of files) {
  // A re-export can cite a local .d.ts file without publishing that module.
  if (sf.isDeclarationFile) continue;
  // An import that the compiler cannot resolve stays visible as a gap, not as a type.
  for (const st of sf.statements) {
    if (ts.isImportDeclaration(st) && ts.isStringLiteral(st.moduleSpecifier)) {
      const resolved = ts.resolveModuleName(st.moduleSpecifier.text, sf.fileName, parsed.options, ts.sys).resolvedModule;
      if (!resolved) gap("module_not_resolved", `cannot resolve ${st.moduleSpecifier.text}`, lineOf(st));
    }
  }
  const moduleSymbol = checker.getSymbolAtLocation(sf);
  if (!moduleSymbol) continue;
  for (const exported of checker.getExportsOfModule(moduleSymbol)) {
    const isAlias = (exported.flags & ts.SymbolFlags.Alias) !== 0;
    const target = isAlias ? checker.getAliasedSymbol(exported) : exported;
    const declarations = target.declarations || [];
    if (!declarations.length) { gap("export_without_declaration", `${exported.getName()} has no declaration`, { file: rel(sf.fileName), line: 1 }); continue; }
    if (!inProject(declarations[0].getSourceFile().fileName)) continue;
    // A name that this module re-exports is stated at its export specifier. `export *` has no
    // specifier: the names that pass through it are not published here, and a gap says so.
    const site = isAlias && (exported.declarations || [])[0];
    if (declarations[0].getSourceFile() !== sf && !site) {
      if (!starred.has(sf.fileName)) {
        starred.add(sf.fileName);
        gap("export_star_not_read", `names re-exported through export * are not published at ${rel(sf.fileName)}`, { file: rel(sf.fileName), line: 1 });
      }
      continue;
    }
    // A re-export is ONE statement at its export specifier, however many overloads the target has.
    const records = declarationOf(target, exported.getName());
    if (isAlias && records.length > 1) {
      gap("alias_overloads_not_carried", `${exported.getName()} re-exports ${records.length} declarations of ${target.getName()}; the alias names the first`, site ? lineOf(site) : undefined);
    }
    for (const record of isAlias ? records.slice(0, 1) : records) {
      out.symbols.push({ module: rel(sf.fileName), exported: true, alias: isAlias, ...(site ? { alias_site: lineOf(site) } : {}), ...record });
    }
  }
}
finish(0);
