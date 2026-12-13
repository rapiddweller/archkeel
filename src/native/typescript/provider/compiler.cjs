// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Only this module reads compiler evidence outside typescript.d.ts (AD-3630).
"use strict";

/** @import * as TS from "typescript" */
/**
 * @typedef {typeof TS & Partial<{
 *   isSupportedSourceFileName(file: string, options: TS.CompilerOptions): boolean,
 *   isDeclarationFileName(file: string): boolean,
 *   hasJSFileExtension(file: string): boolean,
 *   getNodeModulePathParts(file: string): {packageRootIndex: number} | undefined,
 *   containsParseError(node: TS.Node): boolean,
 *   isDeclaration(node: TS.Node): boolean,
 *   isDeclarationName(node: TS.Identifier): boolean,
 *   tryParsePatterns(paths: TS.CompilerOptions["paths"]): unknown,
 *   matchPatternOrExact(patterns: unknown, specifier: string): unknown,
 *   getPathsBasePath(options: TS.CompilerOptions, host: TS.CompilerHost): string
 * }>} Compiler
 * @typedef {TS.Program & Partial<{
 *   getResolvedModuleFromModuleSpecifier(literal: TS.StringLiteralLike): TS.ResolvedModuleWithFailedLookupLocations | undefined,
 *   getResolvedTypeReferenceDirectiveFromTypeReferenceDirective(ref: TS.FileReference, file: TS.SourceFile): TS.ResolvedTypeReferenceDirectiveWithFailedLookupLocations | undefined,
 *   getSourceFileFromReference(file: TS.SourceFile, ref: TS.FileReference): TS.SourceFile | undefined,
 *   getModuleResolutionCache(): TS.ModuleResolutionCache | undefined,
 *   getEmitModuleFormatOfFile(file: TS.SourceFile): TS.ModuleKind
 * }>} Program
 * @typedef {TS.SourceFile & {
 *   parseDiagnostics?: readonly TS.Diagnostic[],
 *   imports?: readonly TS.StringLiteralLike[],
 *   moduleAugmentations?: readonly TS.StringLiteralLike[]
 * }} Source
 * @typedef {TS.ResolvedModuleWithFailedLookupLocations & {
 *   affectingLocations?: readonly string[], resolutionDiagnostics?: readonly TS.Diagnostic[]
 * }} Resolution
 * @typedef {{ts: Compiler, program: Program, host: TS.CompilerHost, source: TS.SourceFile}} Context
 */

class UnsupportedCompiler extends Error {
  /** @param {string} name */
  constructor(name) { super("The compiler does not provide " + name); }
}

/**
 * @template {object} T
 * @template {keyof T & string} K
 * @param {T} owner
 * @param {K} key
 * @returns {NonNullable<T[K]>}
 */
function method(owner, key) {
  const value = owner[key];
  if (typeof value !== "function") throw new UnsupportedCompiler(key);
  return value;
}

/** @param {Compiler} ts @param {string} file @param {TS.CompilerOptions} options */
function supportsTest(ts, file, options) {
  return method(ts, "isSupportedSourceFileName")(file, options);
}

/** @param {Source} source */
function parseFailed(source) {
  if (!Array.isArray(source.parseDiagnostics)) throw new UnsupportedCompiler("parseDiagnostics");
  return source.parseDiagnostics.length !== 0;
}

/** @param {Compiler} ts @param {TS.Node} node */
function intact(ts, node) {
  return !method(ts, "containsParseError")(node);
}

/** @param {typeof TS} ts @param {Source} source */
function* jsDocImports(ts, source) {
  if (!(source.flags & ts.NodeFlags.JavaScriptFile)) return;
  if (!Array.isArray(source.imports)) throw new UnsupportedCompiler("imports");
  for (const literal of source.imports) {
    const node = ts.isJSDocImportTag(literal.parent) ? literal.parent : literal.parent.parent;
    const doc = ts.isImportTypeNode(node) && ts.findAncestor(node.parent, ts.isJSDoc);
    if ((ts.isJSDocImportTag(node) || doc && ts.getJSDocCommentsAndTags(doc.parent).includes(doc))
        && intact(ts, node)) {
      yield { form: "import_type", node, literal, type_only: true, bindings: [] };
    }
  }
}

/** @param {typeof TS} ts @param {Source} source */
function* augmentations(ts, source) {
  if (!Array.isArray(source.moduleAugmentations)) throw new UnsupportedCompiler("moduleAugmentations");
  for (const literal of source.moduleAugmentations) {
    if (!(literal.parent.flags & ts.NodeFlags.GlobalAugmentation)) yield literal;
  }
}

/** @param {Compiler} ts @param {TS.Symbol | undefined} symbol */
function declarations(ts, symbol) {
  // A free JS write can create a symbol with a use site in its declarations.
  return symbol?.declarations?.filter(method(ts, "isDeclaration")) ?? [];
}

/** @param {Compiler} ts @param {TS.Identifier} node */
function isReadName(ts, node) {
  return !method(ts, "isDeclarationName")(node)
    && !(ts.isPropertyAccessExpression(node.parent) && node.parent.name === node);
}

/** @param {typeof TS} ts @param {TS.Type & {intrinsicName?: string}} type */
function isErrorType(ts, type) {
  if (!(type.flags & ts.TypeFlags.Any)) return false;
  if (!type.intrinsicName) throw new UnsupportedCompiler("intrinsicName");
  return type.intrinsicName === "error";
}

/**
 * @param {TS.TypeChecker & {getTypeOnlyAliasDeclaration?(s: TS.Symbol): TS.Declaration | undefined}} checker
 */
function typeOnlyLookup(checker) {
  return method(checker, "getTypeOnlyAliasDeclaration");
}

/** @param {Program} program */
function moduleLookup(program) {
  return method(program, "getResolvedModuleFromModuleSpecifier");
}

/** @param {Program} program @param {TS.SourceFile} source @param {TS.FileReference} reference */
function referencedFile(program, source, reference) {
  return method(program, "getSourceFileFromReference")(source, reference);
}

/** @param {Program} program @param {TS.SourceFile} source @param {TS.FileReference} reference */
function referencedType(program, source, reference) {
  return method(program, "getResolvedTypeReferenceDirectiveFromTypeReferenceDirective")(reference, source)
    ?.resolvedTypeReferenceDirective;
}

/** @param {typeof TS} ts @param {Program} program @param {TS.SourceFile} source */
function emitsCommonJS(ts, program, source) {
  return method(program, "getEmitModuleFormatOfFile")(source) === ts.ModuleKind.CommonJS;
}

/** @param {Compiler} ts @param {string} file */
function declarationFile(ts, file) {
  return method(ts, "isDeclarationFileName")(file);
}

/** @param {Compiler} ts @param {string} filename */
function packageName(ts, filename) {
  const location = method(ts, "getNodeModulePathParts")(filename);
  if (!location || location.packageRootIndex < 0) return null;
  const end = location.packageRootIndex;
  const from = filename.lastIndexOf("/node_modules/", end);
  return from >= 0 ? filename.slice(from + "/node_modules/".length, end) : null;
}

/** @param {Compiler} ts @param {(TS.ResolvedModuleFull | TS.ResolvedTypeReferenceDirective) & {originalPath?: string}} resolved */
function installedPackage(ts, resolved) {
  if (!resolved?.isExternalLibraryImport) return null;
  if (resolved.packageId?.name) return resolved.packageId.name;
  if (!("originalPath" in resolved) || (resolved.originalPath !== undefined && typeof resolved.originalPath !== "string")) {
    throw new UnsupportedCompiler("originalPath");
  }
  const file = resolved.originalPath ?? resolved.resolvedFileName;
  return file && packageName(ts, file);
}

/** @param {Resolution} resolution @param {string} file */
function affectedBy(resolution, file) {
  const paths = resolution.affectingLocations;
  if (!("affectingLocations" in resolution) || (paths !== undefined && !Array.isArray(paths))) {
    throw new UnsupportedCompiler("affectingLocations");
  }
  return paths !== undefined && paths.includes(file);
}

/** @param {Resolution} resolution @param {Context} context @param {TS.Node} [literal] */
function missingWithoutDiagnostic(resolution, {ts, program, source}, literal) {
  if (!resolution || resolution.resolvedModule) return false;
  const diagnostics = resolution.resolutionDiagnostics;
  if (!("resolutionDiagnostics" in resolution)) {
    // A module declared in this file needs no resolver lookup. The checker must confirm it.
    const symbol = literal && program.getTypeChecker().getSymbolAtLocation(literal);
    if (symbol?.declarations?.some(d => ts.isModuleDeclaration(d) && d.getSourceFile() === source)) return true;
    throw new UnsupportedCompiler("resolutionDiagnostics");
  }
  if (diagnostics !== undefined && !Array.isArray(diagnostics)) {
    throw new UnsupportedCompiler("resolutionDiagnostics");
  }
  return !diagnostics?.length;
}

/** @param {Context} ctx @param {TS.Node | undefined} literal @param {string} form */
function resolveReference({ ts, program, host, source }, literal, form, detached = false) {
  if (!literal || !ts.isStringLiteralLike(literal)) return undefined;
  const observed = !detached && moduleLookup(program)(literal);
  if (!detached && (observed || form !== "require")) return observed;
  // The program does not collect bare require calls in TypeScript files, or loads in
  // installed JS excluded by maxNodeModuleJsDepth. Use the same compiler resolver and host.
  const options = program.getCompilerOptions();
  const mode = detached ? ts.getModeForUsageLocation(source, literal, options)
    : program.getModeForUsageLocation(source, literal);
  return ts.resolveModuleName(literal.text, source.fileName, options, host,
    method(program, "getModuleResolutionCache")(), undefined, mode);
}

/** @param {Context} ctx @param {TS.StringLiteralLike} literal @param {TS.ResolvedModule} resolved */
function projectedPath({ts, program, source, host}, literal, resolved) {
  const options = program.getCompilerOptions();
  const specifier = literal.text;
  if (options.moduleResolution !== ts.ModuleResolutionKind.Bundler || !options.paths) return false;
  if (!method(ts, "matchPatternOrExact")(method(ts, "tryParsePatterns")(options.paths), specifier)) return false;
  // A matched pattern can fail. The same compiler must still find the target with the
  // other local-alias lookups disabled before the paths premise can apply.
  const pathsOnly = { ...options, baseUrl: undefined, pathsBasePath: method(ts, "getPathsBasePath")(options, host),
    resolvePackageJsonExports: false, resolvePackageJsonImports: false };
  const mode = program.getModeForUsageLocation(source, literal);
  const result = ts.resolveModuleName(specifier, source.fileName, pathsOnly, host, undefined, undefined, mode);
  return result.resolvedModule?.resolvedFileName === resolved.resolvedFileName;
}

/**
 * @param {{ts: Compiler, program: Program, host: TS.CompilerHost, parseOptions?: TS.CreateSourceFileOptions}} ctx
 * @param {string} file
 */
function installedSource({ts, program, host, parseOptions}, file) {
  const source = program.getSourceFile(file);
  if (source) return { source, detached: false };
  if (!method(ts, "hasJSFileExtension")(file)) return null;
  // The program skips installed JS at its default module depth, even when it resolved
  // the entry. Only these files need a separate syntax tree. The snapshot host owns reads.
  if (!parseOptions?.setExternalModuleIndicator || parseOptions.languageVersion === undefined) {
    throw new UnsupportedCompiler("CreateSourceFileOptions");
  }
  const options = program.getCompilerOptions();
  const cache = method(program, "getModuleResolutionCache")();
  const text = host.readFile(file);
  if (text === undefined) return null;
  const sourceOptions = {
    ...parseOptions,
    impliedNodeFormat: ts.getImpliedNodeFormatForFile(file, cache?.getPackageJsonInfoCache(), host, options),
  };
  return { source: ts.createSourceFile(file, text, sourceOptions, true), detached: true };
}

module.exports = {
  UnsupportedCompiler, supportsTest, parseFailed, intact, jsDocImports, augmentations,
  declarations, isReadName, isErrorType, typeOnlyLookup, moduleLookup, referencedFile,
  referencedType, emitsCommonJS, declarationFile, packageName, installedPackage, affectedBy,
  missingWithoutDiagnostic, resolveReference, projectedPath, installedSource,
};
