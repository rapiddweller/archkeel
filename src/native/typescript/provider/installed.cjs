// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

"use strict";

const { isBuiltin } = require("node:module");
const { references, resolveReference } = require("./imports.cjs");

const MAX_FILES = 20_000;

module.exports = function installed({ ts, program, host, relative, gap, installedEntries, real }) {
  const options = program.getCompilerOptions();
  const cache = program.getModuleResolutionCache();
  const reachable = new Map();
  const incoming = new Map();
  const pending = new Set(installedEntries.map((entry) => entry.file));

  function read(file) {
    const source = program.getSourceFile(file);
    if (source) return { source, detached: false };
    if (!ts.hasJSFileExtension(file)) return null;
    // The program skips installed JS at its default module depth, even when it resolved
    // the entry. Only these files need a separate syntax tree. The snapshot host owns reads.
    const text = host.readFile(file);
    if (text === undefined) return null;
    const sourceOptions = {
      languageVersion: ts.getEmitScriptTarget(options),
      impliedNodeFormat: ts.getImpliedNodeFormatForFile(file, cache?.getPackageJsonInfoCache(), host, options),
      setExternalModuleIndicator: ts.getSetExternalModuleIndicator(options),
    };
    return { source: ts.createSourceFile(file, text, sourceOptions, true), detached: true };
  }

  function link(from, resolved, specifier) {
    const file = resolved?.resolvedFileName;
    if (!file) return `unresolved module ${specifier}`;
    const actual = real ? real(file) : file;
    if (actual && !relative(actual).split("/").includes("node_modules")) return relative(actual);
    pending.add(file);
    if (!incoming.has(file)) incoming.set(file, new Set());
    incoming.get(file).add(from);
    return null;
  }

  function step(file) {
    const opened = read(file);
    if (!opened) return "not read by the compiler";
    const { source, detached } = opened;
    const diagnostics = detached ? source.parseDiagnostics : program.getSyntacticDiagnostics(source);
    if (diagnostics.length) return "syntax prevents complete module evidence";
    const loaders = new Set();
    const namespaces = new Set();
    const context = { ts, program, host, source };
    for (const { form, literal, type_only, bindings = [] } of references(ts, source)) {
      const specifier = literal && ts.isStringLiteralLike(literal) ? literal.text : null;
      if (!specifier) {
        if (!source.isDeclarationFile && (form === "require" || form === "dynamic_import")) {
          return `a loader with an unknown target (computed ${form})`;
        }
        return `unresolved module specifier (${form})`;
      }
      const resolution = resolveReference(context, literal, form, detached);
      const resolved = resolution?.resolvedModule;
      if (isBuiltin(specifier) && (!resolved || !type_only && specifier.startsWith("node:"))) {
        if (specifier === "node:module" || specifier === "module") {
          for (const { symbol, binding, type_only } of bindings) {
            if (type_only) continue;
            if (symbol === "createRequire") loaders.add(binding);
            if (symbol === null || symbol === "default") namespaces.add(binding);
          }
        }
        continue;
      }
      // AD-798: a completed lookup with no file adds no step inside an installed package.
      if (resolution && !resolved && !resolution.resolutionDiagnostics?.length) continue;
      const reason = link(file, resolved, specifier);
      if (reason) return reason;
    }
    if (!source.isDeclarationFile && (loaders.size || namespaces.size)) {
      // A call through the runtime loader can reach code outside the compiler graph.
      function usesLoader(node) {
        if (ts.isCallExpression(node)) {
          const callee = node.expression;
          if (ts.isIdentifier(callee) && loaders.has(callee.text)) return true;
          if (ts.isPropertyAccessExpression(callee) && callee.name.text === "createRequire"
              && ts.isIdentifier(callee.expression) && namespaces.has(callee.expression.text)) return true;
        }
        return ts.forEachChild(node, usesLoader);
      }
      if (usesLoader(source)) return "a loader with an unknown target (createRequire)";
    }
    for (const reference of source.referencedFiles) {
      const target = program.getSourceFileFromReference(source, reference);
      const reason = link(file, target && { resolvedFileName: target.fileName,
        isExternalLibraryImport: program.isSourceFileFromExternalLibrary(target) }, reference.fileName);
      if (reason) return reason;
    }
    for (const reference of source.typeReferenceDirectives) {
      const resolved = detached
        ? ts.resolveTypeReferenceDirective(reference.fileName, source.fileName, options, host,
          undefined, undefined, reference.resolutionMode).resolvedTypeReferenceDirective
        : program.getResolvedTypeReferenceDirectiveFromTypeReferenceDirective(reference, source)?.resolvedTypeReferenceDirective;
      const reason = link(file, resolved, reference.fileName);
      if (reason) return reason;
    }
    for (const literal of source.moduleAugmentations || []) {
      if (ts.isGlobalScopeAugmentation(literal.parent)) continue;
      const resolved = resolveReference(context, literal, "import_type", detached)?.resolvedModule;
      if (!resolved && isBuiltin(literal.text)) continue;
      const reason = link(file, resolved, literal.text);
      if (reason) return reason;
    }
    return null;
  }

  let overBudget = false;
  let count = 0;
  for (const file of pending) {
    if (++count > MAX_FILES) {
      overBudget = true;
      break;
    }
    const reason = step(file);
    if (reason) reachable.set(file, { via: file, reason });
  }
  // Propagate one witness back through the installed graph, including cycles. The import
  // site in project code remains the cited location for every affected entry.
  if (!overBudget) for (const [file, witness] of reachable) {
    for (const from of incoming.get(file) || []) {
      if (!reachable.has(from)) reachable.set(from, witness);
    }
  }
  for (const { file, site } of installedEntries) {
    const witness = overBudget ? { via: file, reason: `more than ${MAX_FILES} installed files` } : reachable.get(file);
    if (!witness) continue;
    const entry = relative(file);
    const through = file === witness.via ? "" : ` through ${relative(witness.via)}`;
    gap("installed_closure", `Installed package can reach project source: ${entry}${through}: ${witness.reason}`, site);
  }
};
