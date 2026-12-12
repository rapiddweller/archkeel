// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

"use strict";

const { isBuiltin } = require("node:module");
const path = require("node:path");
const { operationOf } = require("./runtime.cjs");

const programs = new WeakMap();
const plainAssets = new Set([".css", ".scss", ".svg", ".png", ".jpg", ".gif", ".woff", ".woff2"]);

function writtenRelative(specifier) {
  return specifier.startsWith("./") || specifier.startsWith("../");
}

function resolveReference({ ts, program, host, source }, literal, form, detached = false) {
  if (!literal || !ts.isStringLiteralLike(literal)) return undefined;
  const observed = !detached && program.getResolvedModuleFromModuleSpecifier(literal);
  if (!detached && (observed || form !== "require")) return observed;
  // The program does not collect bare require calls in TypeScript files, or loads in
  // installed JS excluded by maxNodeModuleJsDepth. Use the same compiler resolver and host.
  const options = program.getCompilerOptions();
  const mode = detached ? ts.getModeForUsageLocation(source, literal, options)
    : program.getModeForUsageLocation(source, literal);
  return ts.resolveModuleName(literal.text, source.fileName, options, host,
    program.getModuleResolutionCache(), undefined, mode);
}

function* references(ts, source) {
  const named = (element, typeOnly) => ({
    symbol: (element.propertyName || element.name).text, binding: element.name.text,
    type_only: typeOnly || element.isTypeOnly,
  });
  const namespace = (binding, type_only) => ({ symbol: null, binding, type_only });

  function statement(form, node, literal, bindings, clauseTypeOnly) {
    const inlineTypes = Boolean(bindings.length && bindings.every((binding) => binding.type_only));
    return { form, node, literal, type_only: Boolean(clauseTypeOnly || inlineTypes), bindings,
      inlineTypes: !clauseTypeOnly && inlineTypes };
  }

  function* visit(node) {
    if (ts.isImportDeclaration(node)) {
      const clause = node.importClause;
      const bindings = [];
      if (clause?.name) bindings.push({ symbol: "default", binding: clause.name.text, type_only: clause.isTypeOnly });
      const nested = clause?.namedBindings;
      if (nested && ts.isNamespaceImport(nested)) bindings.push(namespace(nested.name.text, clause.isTypeOnly));
      else if (nested) bindings.push(...nested.elements.map((element) => named(element, clause.isTypeOnly)));
      yield statement("import", node, node.moduleSpecifier, bindings, clause?.isTypeOnly);
    } else if (ts.isExportDeclaration(node) && node.moduleSpecifier) {
      const clause = node.exportClause;
      const bindings = clause && ts.isNamedExports(clause)
        ? clause.elements.map((element) => named(element, node.isTypeOnly))
        : [namespace(clause?.name.text || "*", node.isTypeOnly)];
      yield statement("reexport", node, node.moduleSpecifier, bindings, node.isTypeOnly);
    } else if (ts.isImportEqualsDeclaration(node) && ts.isExternalModuleReference(node.moduleReference)) {
      yield { form: "import_equals", node, literal: node.moduleReference.expression, type_only: node.isTypeOnly };
    } else if (ts.isImportTypeNode(node)) {
      yield { form: "import_type", node, literal: ts.isLiteralTypeNode(node.argument) ? node.argument.literal : null, type_only: true };
    } else if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword) {
      yield { form: "dynamic_import", node, literal: node.arguments[0], type_only: false };
    } else if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === "require") {
      yield { form: "require", node, literal: node.arguments[0], type_only: false };
    }
    const children = [];
    ts.forEachChild(node, (child) => { children.push(child); });
    for (const child of children) yield* visit(child);
  }

  // A repaired region has the compiler's syntax gap, not a dependency observation.
  for (const reference of visit(source)) {
    if (!ts.containsParseError(reference.node)) yield reference;
  }
  // Program-collected literals include the JSDoc dependencies which forEachChild does not visit.
  if (ts.isSourceFileJS(source)) for (const literal of source.imports || []) {
    const node = ts.isJSDocImportTag(literal.parent) ? literal.parent : literal.parent.parent;
    if ((ts.isJSDocImportTag(node) || ts.isImportTypeNode(node) && ts.getJSDocHost(node))
        && !ts.containsParseError(node)) {
      yield { form: "import_type", node, literal, type_only: true };
    }
  }
}

module.exports = function imports({ ts, program, checker, source, relative, gap, host, selected, excluded,
  bundler, installedEntries, real, syntaxDiagnostics = program.getSyntacticDiagnostics(source) }) {
  const options = program.getCompilerOptions();
  const file = relative(source.fileName);
  const rows = [];
  if (!programs.has(program)) programs.set(program, { modules: new WeakMap(), diagnostics: new WeakMap() });
  const { modules, diagnostics } = programs.get(program);
  diagnostics.set(source, syntaxDiagnostics);
  const isRepositoryPath = (file) => file && file !== ".." && !file.startsWith("../") && !path.isAbsolute(file);
  const siteOf = (start, end) => {
    const { line, character } = source.getLineAndCharacterOfPosition(start);
    return { file, line: line + 1, column: character + 1,
      end_line: source.getLineAndCharacterOfPosition(end).line + 1,
      excerpt: source.text.slice(start, Math.min(end, start + 400)).split(/\r\n|[\n\r\u2028\u2029]/, 1)[0].trim() };
  };
  const resolvedAt = (literal) => program.getResolvedModuleFromModuleSpecifier(literal);
  const literalText = (node) => node && ts.isStringLiteralLike(node) ? node.text : null;

  function moduleInfo(sf) {
    if (!sf) return null;
    if (modules.has(sf)) return modules.get(sf);
    if (!diagnostics.has(sf)) diagnostics.set(sf, program.getSyntacticDiagnostics(sf));
    const symbol = checker.getSymbolAtLocation(sf);
    const valid = !diagnostics.get(sf).length && !sf.statements.some((n) => ts.isExportAssignment(n) && n.isExportEquals);
    const info = {
      source: sf, file: relative(sf.fileName), usable: valid && Boolean(symbol),
      exports: new Map(valid && symbol ? checker.getExportsOfModule(symbol).map((exp) => [exp.getName(), exp]) : []),
      stars: sf.statements.filter((n) => ts.isExportDeclaration(n) && n.moduleSpecifier && !n.exportClause),
      routes: new Map(),
    };
    modules.set(sf, info);
    return info;
  }

  function linkedModule(literal) {
    if (!literalText(literal)) return null;
    const resolved = resolvedAt(literal)?.resolvedModule;
    if (!resolved || resolved.isExternalLibraryImport) return null;
    const info = moduleInfo(program.getSourceFile(resolved.resolvedFileName));
    return info && isRepositoryPath(info.file) && info.usable ? info : null;
  }

  function completeNamespace(info) {
    if (info.namespaceComplete !== undefined) return info.namespaceComplete;
    const seen = new Set();
    const pending = [info];
    while (pending.length) {
      const current = pending.pop();
      if (seen.has(current)) continue;
      seen.add(current);
      for (const star of current.stars) {
        const linked = linkedModule(star.moduleSpecifier);
        if (!linked) return (info.namespaceComplete = false);
        pending.push(linked);
      }
    }
    return (info.namespaceComplete = true);
  }

  function aliasHop(declaration, exported) {
    const statement = declaration.parent.parent;
    if (ts.isExportDeclaration(statement) && statement.moduleSpecifier) {
      return [statement.moduleSpecifier, (declaration.propertyName || declaration.name).text];
    }
    const original = checker.getImmediateAliasedSymbol(exported)?.declarations;
    if (original?.length !== 1) return null;
    const alias = original[0];
    if (ts.isImportSpecifier(alias)) return [alias.parent.parent.parent.moduleSpecifier, (alias.propertyName || alias.name).text];
    if (ts.isImportClause(alias)) return [alias.parent.moduleSpecifier, "default"];
    return null;
  }

  // The checker decides membership and identity. Written re-exports carry the route between
  // identities, which the final alias target alone cannot show.
  function route(info, name, seen = new Set()) {
    const exported = info.exports.get(name);
    if (!exported || seen.has(info)) return { hops: [], complete: false };
    const first = { file: info.file, symbol: name };
    const own = exported.declarations?.filter((item) => item.getSourceFile() === info.source) || [];
    const alias = own.find(ts.isExportSpecifier);
    if (own.length && !alias) return { hops: [first], complete: true };
    const nextSeen = new Set(seen).add(info);
    if (alias) {
      const aliasTarget = checker.getImmediateAliasedSymbol(exported);
      if (!aliasTarget) return { hops: [first], complete: false };
      const hop = aliasHop(alias, exported);
      if (!hop) return { hops: [first], complete: true };
      const [literal, imported] = hop;
      const linked = linkedModule(literal);
      if (!linked) {
        const external = resolvedAt(literal)?.resolvedModule?.isExternalLibraryImport;
        return { hops: [first], complete: Boolean(external) };
      }
      const rest = route(linked, imported, nextSeen);
      return { hops: [first, ...rest.hops], complete: rest.complete };
    }

    let best;
    let uncertain = false;
    for (const star of info.stars) {
      const linked = linkedModule(star.moduleSpecifier);
      if (!linked) {
        uncertain = true;
        continue;
      }
      const candidate = linked.exports.get(name);
      if (!candidate) continue;
      if (candidate !== exported) {
        uncertain = true;
        continue;
      }
      const rest = route(linked, name, nextSeen);
      if (rest.complete && best?.complete) uncertain = true;
      if (!best || (rest.complete && !best.complete)) best = rest;
    }
    return { hops: [first, ...(best?.hops || [])], complete: !uncertain && Boolean(best?.complete) };
  }

  function provenRoute(info, name) {
    if (!info.routes.has(name)) info.routes.set(name, route(info, name));
    return info.routes.get(name);
  }

  function projectedPath(specifier, resolved, literal) {
    if (!bundler || options.moduleResolution !== ts.ModuleResolutionKind.Bundler || !options.paths) return false;
    if (!ts.matchPatternOrExact(ts.tryParsePatterns(options.paths), specifier)) return false;
    // A matched pattern can fail. The same compiler must still find the target with the
    // other local-alias lookups disabled before the paths premise can apply.
    const pathsOnly = { ...options, baseUrl: undefined, pathsBasePath: ts.getPathsBasePath(options, host),
      resolvePackageJsonExports: false, resolvePackageJsonImports: false };
    const mode = program.getModeForUsageLocation(source, literal);
    const result = ts.resolveModuleName(specifier, source.fileName, pathsOnly, host, undefined, undefined, mode);
    return result.resolvedModule?.resolvedFileName === resolved.resolvedFileName;
  }

  function localTarget(resolution, row, literal) {
    const { resolvedModule: resolved } = resolution;
    const targetFile = relative(resolved.resolvedFileName);
    if (excluded?.has(targetFile)) {
      const reason = "Production import targets excluded test source: " + targetFile;
      gap("module_outside_scope", reason, row.site);
      return unresolved(reason);
    }
    const declaration = ts.isDeclarationFileName(targetFile);
    let runtime_file = declaration ? null : targetFile;
    const relativePath = writtenRelative(row.specifier);
    const directoryPackage = relativePath && resolution.affectingLocations?.includes(
      path.resolve(path.dirname(source.fileName), row.specifier, "package.json"));
    let reason;
    if (!row.type_only) {
      if (declaration) reason = `Runtime implementation unavailable for declaration: ${targetFile}`;
      else if (row.form === "require") {
        const isDirectRuntime = /\.(?:[cm]?js|jsx|json)$/.test(row.specifier);
        const exact = path.resolve(path.dirname(source.fileName), row.specifier);
        if (relativePath && (!isDirectRuntime || resolved.resolvedFileName !== exact)) {
          reason = isDirectRuntime ? `CommonJS runtime file is unavailable: ${row.specifier}`
            : `CommonJS runtime target is not proven: ${row.specifier}`;
        }
      }
      if (!reason && directoryPackage) reason = `Local directory runtime metadata is not proven: ${row.specifier}`;
      if (!reason && !relativePath && !projectedPath(row.specifier, resolved, literal)) {
        reason = `Local alias runtime conditions are not proven: ${row.specifier}`;
      }
    }
    if (reason) {
      runtime_file = null;
      gap("module_runtime_not_resolved", reason, row.site);
    }
    if (selected && !selected.has(targetFile)) {
      gap("module_outside_scope", `Local dependency outside selected source scope: ${targetFile}`, row.site);
    }
    return { kind: "local", file: targetFile, runtime_file, declaration_file: declaration ? targetFile : null };
  }

  const unresolved = (reason) => ({ kind: "unresolved", reason });
  function targetOf(resolution, row, literal) {
    const { specifier, site } = row;
    if (specifier === null) return unresolved(`Computed ${row.form} cannot be resolved`);
    const resolved = resolution?.resolvedModule;
    if (isBuiltin(specifier) && (!resolved || specifier.startsWith("node:"))) return { kind: "builtin", name: specifier };
    if (resolved) {
      const file = relative(resolved.resolvedFileName);
      const installed = file.split("/").includes("node_modules");
      if (resolved.isExternalLibraryImport || installed) {
        const actual = real ? real(resolved.resolvedFileName) : resolved.resolvedFileName;
        if (actual && !relative(actual).split("/").includes("node_modules")) {
          const reason = `Installed package links to workspace source: ${relative(actual)}`;
          gap("module_workspace_link", reason, site);
          return unresolved(reason);
        }
        const name = installedPackage(resolved);
        if (name) {
          installedEntries?.push({ file: resolved.resolvedFileName, site, type_only: row.type_only });
          return { kind: "external", package: name };
        }
      } else if (isRepositoryPath(file)) {
        return localTarget(resolution, row, literal);
      }
    }
    // Plain assets carry no code. Observe the exact written resource without an alias,
    // a suffix probe, or a claim that the configured build loads it.
    if (!resolved && !row.type_only && writtenRelative(specifier) && plainAssets.has(path.extname(specifier))) {
      const asset = path.resolve(path.dirname(source.fileName), specifier);
      if (isRepositoryPath(relative(asset)) && host.fileExists(asset)) return { kind: "external", package: "bundler:asset" };
    }
    const reason = `Unresolved module: ${specifier}`;
    gap("unresolved_import", reason, site);
    return unresolved(reason);
  }

  function push(row, bindings, resolution, literal, runtimeSideEffect) {
    const target = targetOf(resolution, runtimeSideEffect ? { ...row, type_only: false } : row, literal);
    const targetFile = target.kind === "local" ? program.getSourceFile(resolution.resolvedModule.resolvedFileName) : null;
    const info = targetFile && moduleInfo(targetFile);
    const base = { ...row, target, symbol: null, binding: null, symbols_known: false,
      reexport_chain: null, route_complete: null };
    if (!bindings.length || runtimeSideEffect) {
      const type_only = runtimeSideEffect ? false : row.type_only;
      const staticObject = (row.form === "import" || row.form === "import_equals")
        && row.module_level && !type_only && target.kind === "local" && target.runtime_file;
      rows.push({ ...base, type_only, symbols_known: Boolean(staticObject && targetFile
        && !diagnostics.get(targetFile).length && !syntaxDiagnostics.length && (!selected || selected.has(target.file))) });
    }
    for (const binding of bindings) {
      const bound = { ...base, ...binding, reexport_chain: [] };
      if (!info?.usable || (!binding.type_only && !target.runtime_file)) {
        rows.push(bound);
        continue;
      }
      if (binding.symbol === null) {
        const names = [...info.exports.keys()].filter((name) => row.form !== "reexport"
          || binding.binding !== "*" || name !== "default").sort();
        if (!completeNamespace(info) || !names.length) {
          rows.push({ ...bound, route_complete: completeNamespace(info) });
          continue;
        }
        for (const name of names) {
          const { hops, complete } = provenRoute(info, name);
          rows.push({ ...bound, symbol: name, symbols_known: true, reexport_chain: hops, route_complete: complete });
        }
        continue;
      }
      const { hops, complete } = provenRoute(info, binding.symbol);
      if (!hops.length) {
        gap("module_export_not_resolved", `Unresolved export: ${row.specifier}:${binding.symbol}`, row.site);
      }
      rows.push({ ...bound, symbols_known: Boolean(hops.length), reexport_chain: hops, route_complete: complete });
    }
  }

  function write({ form, node, literal, type_only, bindings = [], inlineTypes }) {
    const start = node.getStart(source);
    const end = node.getEnd();
    const specifier = literalText(literal);
    const site = siteOf(start, end);
    const runtimeCall = form === "dynamic_import" || form === "require";
    if (specifier === null && !runtimeCall) {
      gap("module_not_resolved", `Missing module specifier: ${form}`, site);
    }
    const module_level = !runtimeCall && form !== "import_type" && node.parent === source;
    const fixed_runtime_load = form === "require" && Boolean(specifier) && !source.isDeclarationFile;
    const operation = runtimeCall && specifier === null ? operationOf(ts, node, relative) : undefined;
    const resolution = resolveReference({ ts, program, host, source }, literal, form);
    // Verbatim inline type clauses emit empty braces and retain the module load.
    const runtimeSideEffect = inlineTypes && options.verbatimModuleSyntax && !source.isDeclarationFile;
    push({ form, site, specifier, type_only, module_level, fixed_runtime_load, ...(operation ? { operation } : {}) },
      bindings, resolution, literal, runtimeSideEffect);
  }

  function realRequire(node) {
    const symbol = checker.getSymbolAtLocation(node.expression);
    const declarations = symbol?.declarations || [];
    const nodeRequire = declarations.length && declarations.every((d) => {
      const sf = d.getSourceFile();
      return sf.isDeclarationFile && relative(sf.fileName).includes("node_modules/@types/node/");
    });
    const commonjs = program.getEmitModuleFormatOfFile(source) === ts.ModuleKind.CommonJS;
    return commonjs && (!declarations.length || nodeRequire);
  }

  function installedPackage(resolved) {
    if (!resolved?.isExternalLibraryImport) return null;
    if (resolved.packageId?.name) return resolved.packageId.name;
    const filename = resolved.originalPath || resolved.resolvedFileName;
    const location = ts.getNodeModulePathParts(filename);
    if (!location || location.packageRootIndex < 0) return null;
    const end = location.packageRootIndex;
    const from = filename.lastIndexOf("/node_modules/", end);
    return from >= 0 ? filename.slice(from + "/node_modules/".length, end) : null;
  }

  function directiveRow(site, specifier, target) {
    rows.push({ form: "import_type", site, specifier, type_only: true, module_level: false,
      fixed_runtime_load: false, target, symbol: null,
      binding: null, symbols_known: false, reexport_chain: null, route_complete: null });
  }

  for (const reference of source.typeReferenceDirectives) {
    const site = siteOf(reference.pos, reference.end);
    const resolved = program.getResolvedTypeReferenceDirectiveFromTypeReferenceDirective(reference, source)?.resolvedTypeReferenceDirective;
    const specifier = installedPackage(resolved);
    if (!specifier || !ts.isDeclarationFileName(resolved.resolvedFileName)) {
      gap("module_not_resolved", `Unresolved triple-slash types reference: ${reference.fileName}`, site);
      continue;
    }
    installedEntries?.push({ file: resolved.resolvedFileName, site, type_only: true });
    directiveRow(site, specifier, { kind: "external", package: specifier });
  }
  for (const reference of source.referencedFiles) {
    const site = siteOf(reference.pos, reference.end);
    const target = program.getSourceFileFromReference(source, reference);
    const file = target && relative(target.fileName);
    if (!isRepositoryPath(file) || target === source || program.isSourceFileFromExternalLibrary(target)) {
      gap("reference_not_observed", `Unobserved triple-slash reference: ${reference.fileName}`, site);
      continue;
    }
    if (selected && !selected.has(file)) {
      gap("module_outside_scope", `Local dependency outside selected source scope: ${file}`, site);
    }
    directiveRow(site, reference.fileName, { kind: "local", file, runtime_file: null,
      declaration_file: target.isDeclarationFile ? file : null });
  }
  for (const reference of source.libReferenceDirectives) {
    gap("reference_not_observed", `Unobserved triple-slash reference: ${reference.fileName}`,
      siteOf(reference.pos, reference.end));
  }
  for (const reference of references(ts, source)) {
    const { form, node } = reference;
    if (form === "require" && !realRequire(node)) {
      gap("require_binding_unproven", "Unproven or shadowed require call", siteOf(node.getStart(source), node.getEnd()));
    } else {
      write(reference);
    }
  }
  rows.sort((a, b) => a.site.line - b.site.line || a.site.column - b.site.column);
  return rows;
};

module.exports.references = references;
module.exports.resolveReference = resolveReference;
