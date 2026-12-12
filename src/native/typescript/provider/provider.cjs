// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The declaration provider of a TypeScript project (AD-3420).
//
// Usage: node provider.cjs --tsconfig <path> --root <dir> [--diagnostics]
// Selected modes: --code-index or --verification, --files <absolute JSON> [--compiler <absolute JS>].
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
const codeIndex = args.includes("--code-index");
const selectedMode = codeIndex || args.includes("--verification");
const sha256 = (data) => crypto.createHash("sha256").update(data).digest("hex");
const out = { schema: "archkeel-typescript-declarations-1", provider: null, inputs: [], symbols: [], gaps: [] };
// Let Node drain the output pipe before the process exits.
const finish = (code) => { process.exitCode = code; process.stdout.write(JSON.stringify(out)); };
const gap = (cause, reason, at) => out.gaps.push({ cause, reason, ...(at ? { at } : {}) });

if (!tsconfigPath || !root) { gap("usage", "node provider.cjs --tsconfig <path> --root <dir>"); return finish(2); }

// The compiler is the one of the project: a `node_modules/typescript` of the folder of the tsconfig
// or of a folder above it. Node also searches global folders; a compiler found only there is not
// part of the snapshot key (`core_explorer_identity.py`), so it is refused (AD-3420).
const compilerOf = (folder) => {
  const load = createRequire(path.join(folder, "noop.js"));
  const found = load.resolve("typescript/package.json");
  for (let dir = folder; ; dir = path.dirname(dir)) {
    const candidate = path.join(dir, "node_modules", "typescript", "package.json");
    if (fs.existsSync(candidate) && fs.realpathSync(candidate) === found) return load("typescript");
    if (path.dirname(dir) === dir) throw new Error("global");
  }
};
let ts;
try {
  const compiler = option("--compiler");
  if (selectedMode && args.includes("--compiler")) {
    if (!compiler || !path.isAbsolute(compiler) || path.basename(compiler) !== "typescript.js") throw new Error("compiler path");
    ts = require(compiler);
  } else ts = compilerOf(path.dirname(tsconfigPath));
} catch (error) {
  gap("typescript_not_found", `the project has no typescript package in a node_modules folder at or above ${path.dirname(tsconfigPath)}`);
  return finish(0);
}
const inside = (directory, file) => {
  const relative = path.relative(directory, file);
  return relative !== ".." && !relative.startsWith(".." + path.sep) && !path.isAbsolute(relative);
};
let tsconfigBytes;
try {
  if (selectedMode && !inside(root, fs.realpathSync(tsconfigPath))) throw new Error("tsconfig leaves the repository");
  tsconfigBytes = fs.readFileSync(tsconfigPath);
} catch (error) {
  gap("tsconfig_unreadable", `${path.relative(root, tsconfigPath)}: ${error.code || error.message}`);
  return finish(0);
}
out.provider = {
  typescript: ts.version, node: process.version,
  script_sha256: sha256(fs.readFileSync(__filename)),
  tsconfig: path.relative(root, tsconfigPath), tsconfig_sha256: sha256(tsconfigBytes),
};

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
// The Git comparison and the working tree must see the same dependency boundary.
const inventory = option("--inputs");
const available = inventory && new Set(fs.readFileSync(inventory, "utf8").split("\0"));
const compilerLib = fs.realpathSync(path.dirname(ts.getDefaultLibFilePath({})));
function allowed(file) {
  try {
    const real = fs.realpathSync(file);
    return (inside(root, real) && (!available || (path.resolve(file) === real
      && available.has(path.relative(root, real).split(path.sep).join("/")))))
      || (path.dirname(real) === compilerLib && /^lib(?:\.[\w.-]+)?\.d\.ts$/.test(path.basename(real)));
  } catch { return false; }
}
const read = (file) => {
  if (selectedMode && !allowed(file)) return undefined;
  let buffer;
  try { buffer = file === tsconfigPath ? tsconfigBytes : fs.readFileSync(file); } catch { return undefined; }
  digests.set(path.resolve(file), sha256(buffer));
  return decode(buffer);
};

let selected;
if (selectedMode) {
  try {
    const input = option("--files");
    const listing = input && path.isAbsolute(input) && JSON.parse(fs.readFileSync(input, "utf8"));
    if (!Array.isArray(listing)) throw new Error("--files requires an absolute JSON string[]");
    selected = new Set(listing.map((file) => {
      if (typeof file !== "string" || !file || file.includes("\0") || file.includes("\\")
          || path.isAbsolute(file) || path.posix.normalize(file) !== file || file.split("/").includes("..")) {
        throw new Error("selected paths must be normalized repository-relative paths");
      }
      const absolute = path.resolve(root, file);
      if (!inside(root, absolute) || fs.realpathSync(absolute) !== absolute || !fs.statSync(absolute).isFile()) {
        throw new Error("selected source must be a regular file inside the repository");
      }
      return absolute;
    }));
  } catch (error) { gap("index_input", error.message); return finish(2); }
}
const sys = selectedMode ? { ...ts.sys, readFile: read, fileExists: (file) => allowed(file) && ts.sys.fileExists(file) } : ts.sys;
const config = ts.readConfigFile(tsconfigPath, read);
if (config.error) { gap("tsconfig_unreadable", ts.flattenDiagnosticMessageText(config.error.messageText, "\n")); return finish(0); }
const parsed = ts.parseJsonConfigFileContent(config.config, sys, path.dirname(tsconfigPath));
// A configuration that fails to load (a missing `extends`, an unknown option, no input file) leaves
// the compiler on fallback settings. Facts of such a run are not those of the project: each error is
// a gap and NO symbol is published (AD-3420).
const configErrors = parsed.errors.filter((error) => !selectedMode || ![18002, 18003].includes(error.code));
for (const error of configErrors) {
  gap("tsconfig_error", `TS${error.code}: ${ts.flattenDiagnosticMessageText(error.messageText, "\n")}`);
}
if (configErrors.length) return finish(0);
const options = { ...parsed.options, noEmit: true };
const host = ts.createCompilerHost(options);
host.readFile = read;
if (selectedMode) host.fileExists = sys.fileExists;
const program = ts.createProgram({ rootNames: selectedMode ? [...selected] : parsed.fileNames, options, host,
  projectReferences: selectedMode ? parsed.projectReferences : undefined });
const checker = program.getTypeChecker();

const rel = (file) => path.relative(root, file).split(path.sep).join("/");
const inProject = (file) => file.startsWith(root + path.sep) && !file.includes(`${path.sep}node_modules${path.sep}`);
const files = program.getSourceFiles().filter((sf) => selectedMode ? selected.has(path.resolve(sf.fileName)) : inProject(sf.fileName) && !sf.isDeclarationFile);
if (wantDiagnostics) {
  const counts = {};
  for (const d of ts.getPreEmitDiagnostics(program)) counts[`TS${d.code}`] = (counts[`TS${d.code}`] || 0) + 1;
  out.provider.diagnostics = counts;
}

const lineOf = (node, positionOf) => {
  const sf = node.getSourceFile();
  const start = positionOf ?? node.getStart(sf);
  const position = sf.getLineAndCharacterOfPosition(start);
  const shown = { file: rel(sf.fileName), line: position.line + 1 };
  if (!selectedMode) return shown;
  return { ...shown, column: Buffer.byteLength(sf.text.slice(start - position.character, start)),
    end_line: sf.getLineAndCharacterOfPosition(node.getEnd()).line + 1 };
};
const isError = (type) => (type.flags & ts.TypeFlags.Any) !== 0 && type.intrinsicName === "error";
const KEYWORDS = new Map([
  [ts.SyntaxKind.StringKeyword, "string"], [ts.SyntaxKind.NumberKeyword, "number"], [ts.SyntaxKind.BooleanKeyword, "boolean"],
  [ts.SyntaxKind.BigIntKeyword, "bigint"], [ts.SyntaxKind.SymbolKeyword, "symbol"], [ts.SyntaxKind.ObjectKeyword, "object"],
]);

// Where the compiler says that a name is declared: the identity of a type reference.
function bindingOf(node) {
  const symbol = unalias(checker.getSymbolAtLocation(node));
  if (!symbol) return { binding: "unproven", cause: "unbound" };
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
  if (!selectedMode && !written) gap("parameter_type_not_written", `parameter ${record.name} has no written type`, lineOf(parameter));
  return record;
}

function operationOf(name, fn, kind, exportedAs) {
  const signature = checker.getSignatureFromDeclaration(fn);
  const record = {
    kind, name: exportedAs, declared_name: name, declaration: lineOf(fn),
    async: !!(ts.getCombinedModifierFlags(fn) & ts.ModifierFlags.Async),
    generic: (fn.typeParameters || []).map((p) => p.name.text),
    parameters: fn.parameters.map(parameterOf),
    signature_complete: selectedMode ? !!signature : !!fn.type && fn.parameters.every((p) => !!p.type),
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

const inlineFunction = (node) => !!node && (ts.isArrowFunction(node) || ts.isFunctionExpression(node));
const callableField = (d) => codeIndex && ts.isPropertyDeclaration(d) && plainName(d.name) && inlineFunction(d.initializer);
const callableMember = (node) => ts.isMethodDeclaration(node) || ts.isConstructorDeclaration(node);
const visibilityOf = (node) => {
  const flags = ts.getCombinedModifierFlags(node);
  return (node.name && ts.isPrivateIdentifier(node.name)) || (flags & ts.ModifierFlags.Private)
    ? "private" : (flags & ts.ModifierFlags.Protected) ? "protected" : "public";
};
const plainName = (node) => node && (ts.isIdentifier(node) || ts.isPrivateIdentifier(node) || ts.isStringLiteralLike(node) || ts.isNumericLiteral(node));
const fieldOf = (node) => ({ name: selectedMode && plainName(node.name) ? node.name.text : node.name.getText(),
  written: node.type?.getText() ?? null, optional: !!node.questionToken, shape: node.type ? shapeOf(node.type) : null,
  declaration: lineOf(node), ...(selectedMode ? { visibility: visibilityOf(node), is_static: !!(ts.getCombinedModifierFlags(node) & ts.ModifierFlags.Static) } : {}) });
function inventories(node, modeled) {
  if (!selectedMode) return {};
  const decorated = (member) => ts.canHaveDecorators(member) && !!ts.getDecorators(member)?.length;
  const complete = !decorated(node) && !(node.heritageClauses || []).length
    && node.members.every((member) => !decorated(member) && modeled(member));
  return { fields_complete: complete, methods_complete: complete };
}
function recordOf(d, name, declared = name) {
  if (ts.isFunctionDeclaration(d) || callableMember(d)) {
    return operationOf(declared, d, callableMember(d) ? "method" : "function", name);
  }
  if (ts.isVariableDeclaration(d) && inlineFunction(d.initializer)) {
    return operationOf(declared, d.initializer, "function", name);
  }
  const base = { name, declared_name: declared, declaration: lineOf(d) };
  if (ts.isInterfaceDeclaration(d)) return {
    ...base, kind: "interface", generic: (d.typeParameters || []).map((p) => p.name.text),
    extends: (d.heritageClauses || []).flatMap((h) => h.types.map((t) => shapeOf(t))),
    fields: d.members.filter(ts.isPropertySignature).map(fieldOf),
    ...inventories(d, (m) => ts.isPropertySignature(m) && plainName(m.name)),
  };
  if (ts.isTypeAliasDeclaration(d)) return { ...base, kind: "type_alias", written: d.type.getText(), shape: shapeOf(d.type) };
  if (ts.isClassDeclaration(d)) return { ...base, kind: "class", ...(selectedMode ? {
    fields: d.members.filter((m) => ts.isPropertyDeclaration(m) && !callableField(m)).map(fieldOf),
    ...inventories(d, (m) => (ts.isPropertyDeclaration(m) && plainName(m.name))
      || (ts.isMethodDeclaration(m) && plainName(m.name) && !!m.body)
      || (ts.isConstructorDeclaration(m) && !!m.body && m.parameters.every((p) => !ts.isParameterPropertyDeclaration(p, m)))),
  } : {}) };
  if (ts.isEnumDeclaration(d)) return { ...base, kind: "enum", ...(selectedMode ? {
    fields: d.members.filter((m) => plainName(m.name)).map(fieldOf),
    ...inventories(d, (m) => plainName(m.name)),
  } : {}) };
  if (ts.isVariableDeclaration(d)) return { ...base, kind: "const", written: d.type ? d.type.getText() : null };
  return null;
}

function declarationOf(symbol, exportedAs) {
  // Overload signatures are the public surface. The implementation is indexed only in code mode.
  const declared = symbol.declarations || [];
  const overloaded = declared.some((d) => ts.isFunctionDeclaration(d) && !d.body);
  return declared
    .filter((d) => !(ts.isFunctionDeclaration(d) && overloaded && d.body))
    .map((d) => recordOf(d, exportedAs, symbol.getName()))
    .filter(Boolean);
}

// Index implementations as selected source instead of duplicating their public overload signatures.
function codeDeclarations() {
  const anchors = new Map(), tests = new Map(), emitted = new Map(), calls = [];
  function visit(node, caller, outer) {
    const owner = publish(node);
    if (caller && (ts.isCallExpression(node) || ts.isNewExpression(node))) calls.push({ node, caller });
    ts.forEachChild(node, (child) => {
      // Names and decorators run during class definition. Instance initializers have no written caller.
      let scope = caller;
      if (ts.isDecorator(child)) scope = outer;
      else if (ts.isFunctionLike(node) && child !== node.name) scope = owner;
      else if (ts.isPropertyDeclaration(node) && child === node.initializer
          && !(ts.getCombinedModifierFlags(node) & ts.ModifierFlags.Static)) scope = undefined;
      visit(child, scope, caller);
    });
  }
  function publish(node) {
    const accessor = codeIndex && ts.isAccessor(node) && !!node.body;
    const fn = inlineFunction(node) || accessor;
    const field = fn && callableField(node.parent);
    const variable = fn && ts.isVariableDeclaration(node.parent) && node.parent.initializer === node;
    if (ts.isVariableDeclaration(node) && inlineFunction(node.initializer)) return;
    if (!fn && !node.name && !ts.isConstructorDeclaration(node)) return;
    const member = field || callableMember(node) || (accessor && ts.isClassDeclaration(node.parent));
    if ((ts.isFunctionDeclaration(node) || member) && !node.body) return;
    const source = variable || field ? node.parent : node;
    const label = codeIndex && fn && ts.isCallExpression(node.parent)
      && node.parent.arguments[1] === node && testLabel(node.parent);
    const at = lineOf(node);
    const prefix = accessor ? (ts.isGetAccessorDeclaration(node) ? "get " : "set ") : "";
    const base = label || (source.name && prefix + source.name.getText()) || (fn ? "<callback>" : ts.isConstructorDeclaration(node) ? "constructor" : null);
    if (!base) return;
    const name = base.replaceAll("%", "%25").replaceAll(".", "%2E")
      + (fn && !variable && !field && !label ? ` [${at.line}:${at.column}]` : "");
    const record = fn && !variable ? operationOf(base, node, member ? "method" : "function", name) : recordOf(source, name, base);
    if (!record) return;
    const parent = member && emitted.get(source.parent);
    if (member && !parent) return;
    const visibility = parent ? visibilityOf(source) : exportedFrom(source) ? "public" : "private";
    const row = {
      module: at.file, alias: false, exported: parent ? parent.exported && visibility === "public" : visibility === "public",
      visibility, is_test: !!label,
      ...(parent ? { parent: parent.declaration,
        is_static: !!(ts.getCombinedModifierFlags(source) & ts.ModifierFlags.Static) } : {}), ...record,
    };
    emitted.set(node, row);
    if (label) {
      const key = JSON.stringify([at.file, label]);
      if (!tests.has(key)) tests.set(key, []);
      tests.get(key).push(row);
    }
    out.symbols.push(row);
    if (codeIndex && (fn || ts.isFunctionDeclaration(node) || callableMember(node))) {
      if (!accessor && (!variable || (source.parent.flags & ts.NodeFlags.Const))) anchors.set(source, row.declaration);
      return row.declaration;
    }
  }
  for (const sf of files) visit(sf);
  for (const group of tests.values()) {
    if (group.length > 1) for (const row of group) row.name += ` [${row.declaration.line}:${row.declaration.column}]`;
  }
  if (codeIndex) out.calls = codeCalls(anchors, calls);
}
const unalias = (symbol) => symbol && ((symbol.flags & ts.SymbolFlags.Alias) ? checker.getAliasedSymbol(symbol) : symbol);
const exportsByFile = new Map();
function exportedFrom(node) {
  const sf = node.getSourceFile();
  if (!exportsByFile.has(sf)) {
    const module = checker.getSymbolAtLocation(sf);
    const exported = module ? checker.getExportsOfModule(module).map(unalias) : [];
    exportsByFile.set(sf, new Set(exported));
  }
  return !!node.name && exportsByFile.get(sf).has(checker.getSymbolAtLocation(node.name));
}

function testLabel(call) {
  if (!ts.isIdentifier(call.expression) || call.questionDotToken || call.arguments.length !== 2) return null;
  const [title] = call.arguments;
  if (!ts.isStringLiteralLike(title)) return null;
  const binding = checker.getSymbolAtLocation(call.expression);
  if (binding?.declarations?.length !== 1) return null;
  const [spec] = binding.declarations;
  const named = ts.isImportSpecifier(spec);
  if (!named && !ts.isImportClause(spec)) return null;
  const clause = named ? spec.parent.parent : spec;
  if (spec.isTypeOnly || clause.isTypeOnly) return null;
  if (named && !["test", "it"].includes((spec.propertyName || spec.name).text)) return null;
  const module = clause.parent.moduleSpecifier;
  if (!ts.isStringLiteral(module) || !["node:test", "@jest/globals", "vitest"].includes(module.text)) return null;
  if (!named && module.text !== "node:test") return null;
  const resolved = program.getResolvedModuleFromModuleSpecifier(module)?.resolvedModule;
  if (resolved) return packageSource(resolved.resolvedFileName, module.text) ? title.text : null;
  if (module.text === "node:test") return title.text;
  const actual = unalias(binding)?.declarations || [];
  if (actual.length) return actual.some((d) => packageSource(d.getSourceFile().fileName, module.text)) ? title.text : null;
  return declaredRunner(call.getSourceFile(), module.text) ? title.text : null;
}
function packageSource(file, specifier) {
  return file.split(path.sep).join("/").includes(`/node_modules/${specifier}/`);
}
const runnerManifests = new Map();
function declaredRunner(sf, name) {
  const directory = path.dirname(sf.fileName);
  if (!runnerManifests.has(directory)) {
    const manifest = ts.findConfigFile(directory, sys.fileExists, "package.json");
    let parsed;
    try { if (manifest) parsed = JSON.parse(read(manifest)); } catch {}
    runnerManifests.set(directory, parsed);
  }
  const manifest = runnerManifests.get(directory);
  return [manifest?.devDependencies?.[name], manifest?.dependencies?.[name]]
    .some((value) => typeof value === "string" && /^[~^]?\d/.test(value));
}
function codeCalls(anchors, calls) {
  function valueSymbol(expr) {
    const symbol = checker.getSymbolAtLocation(expr);
    if (!symbol || checker.getTypeOnlyAliasDeclaration(symbol)) return undefined;
    while (ts.isPropertyAccessExpression(expr) || ts.isElementAccessExpression(expr)) {
      expr = expr.expression;
      const receiver = checker.getSymbolAtLocation(expr);
      if (receiver && checker.getTypeOnlyAliasDeclaration(receiver)) return undefined;
    }
    return symbol;
  }
  function target(call, symbol) {
    const type = checker.getTypeAtLocation(call.expression);
    if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown | ts.TypeFlags.Union)) return null;
    const signature = checker.getResolvedSignature(call)?.declaration;
    if (!signature) return null;
    let declarations = unalias(symbol)?.declarations || [];
    const alias = declarations.length === 1 && declarations[0];
    if (alias && ts.isVariableDeclaration(alias) && !alias.type && (alias.parent.flags & ts.NodeFlags.Const)
        && alias.initializer && (ts.isIdentifier(alias.initializer) || ts.isPropertyAccessExpression(alias.initializer))) {
      declarations = unalias(valueSymbol(alias.initializer))?.declarations || [];
    }
    if (ts.isNewExpression(call)) {
      if (!ts.isConstructorDeclaration(signature) || !declarations.includes(signature.parent)) return null;
      declarations = signature.parent.members.filter(ts.isConstructorDeclaration);
    } else if (!declarations.some((node) => node === signature || node.initializer === signature)) return null;
    const places = declarations.map((node) => anchors.get(node)).filter(Boolean);
    return places.length === 1 ? places[0] : null;
  }
  return calls.map(({ node, caller }) => {
    // Nested call expressions can start at the same token. The opening paren identifies the site.
    const open = node.getChildren().find((child) => child.kind === ts.SyntaxKind.OpenParenToken);
    const symbol = valueSymbol(node.expression);
    const specifier = ts.isIdentifier(node.expression) && symbol?.declarations?.length === 1 && symbol.declarations[0];
    const clause = specifier && ts.isImportSpecifier(specifier) ? specifier.parent.parent : null;
    return { caller, target: target(node, symbol),
      site: lineOf(node, open?.getStart() ?? node.expression.getStart()), expression: node.expression.getText(),
      import_site: clause ? lineOf(clause.parent) : undefined };
  });
}
if (typeof program.getResolvedModuleFromModuleSpecifier !== "function" ||
    (codeIndex && typeof checker.getTypeOnlyAliasDeclaration !== "function")) {
  gap("unsupported_compiler", "the compiler does not expose module or value-alias evidence");
  if (selectedMode) { out.provider = null; return finish(0); }
} else for (const sf of files) for (const statement of sf.statements) {
  if (ts.isImportDeclaration(statement) && ts.isStringLiteral(statement.moduleSpecifier)
      && !program.getResolvedModuleFromModuleSpecifier(statement.moduleSpecifier)?.resolvedModule) {
    gap("module_not_resolved", `cannot resolve ${statement.moduleSpecifier.text}`, lineOf(statement));
  }
}
if (selectedMode) codeDeclarations();
const required = selected || new Set(files.map((sf) => path.resolve(sf.fileName)));
for (const file of required) if (!digests.has(file)) gap("input_not_read", "the compiler gave no bytes for " + rel(file), { file: rel(file), line: 1 });
for (const [file, digest] of digests) {
  if (selectedMode ? inside(root, file) : required.has(file)) out.inputs.push({ path: rel(file), sha256: digest });
}
if (selectedMode) return finish(0);
const starred = new Set();
for (const sf of files) {
  const moduleSymbol = checker.getSymbolAtLocation(sf);
  if (!moduleSymbol) continue;
  for (const exported of checker.getExportsOfModule(moduleSymbol)) {
    const isAlias = (exported.flags & ts.SymbolFlags.Alias) !== 0;
    const target = unalias(exported);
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
return finish(0);
