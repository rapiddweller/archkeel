// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

"use strict";
/** @import * as TS from "typescript" */
const evidence = require("./compiler.cjs");
const fs = require("node:fs");
const path = require("node:path");

// The compiler owns project configuration, source selection and dependency closure.
// Only the repository boundary, test policy and Git inventory belong to ArchKeel.
/**
 * @param {{ts: typeof TS, root: string, tsconfigPath: string, option: (key:string)=>string | null,
 *   sha256:(data:Buffer)=>string, scope: {roots:string[], tests:string[], excluded:string[], page_inputs:unknown[],
 *   snapshot?:boolean, depth?:number}, out: {provider:object, depth?:string, gaps:{cause:string}[]},
 *   gap:(cause:string, reason:string)=>void}} input
 */
module.exports = function project({ts,root,tsconfigPath,option,sha256,scope,out,gap}) {
  const inside = (directory, file) => {
    const relative = path.relative(directory, file);
    return relative !== ".." && !relative.startsWith(".." + path.sep) && !path.isAbsolute(relative);
  };
  // The Git comparison and the working tree must see the same dependency boundary.
  const inventory = option("--inputs");
  const available = inventory && new Set(fs.readFileSync(inventory, "utf8").split("\0"));
  const compilerLib = fs.realpathSync(path.dirname(ts.getDefaultLibFilePath({})));
  function admitted(file, directory = false) {
    try {
      const target = fs.realpathSync(file);
      if (inside(root, target)) {
        if (directory || !available || (path.resolve(file) === target &&
            available.has(path.relative(root, target).split(path.sep).join("/")))) return target;
      }
      if (path.dirname(target) === compilerLib && /^lib(?:\.[\w.-]+)?\.d\.ts$/.test(path.basename(target))) return target;
    } catch (error) {
      if (!["ENOENT", "ENOTDIR", "ELOOP", "ENAMETOOLONG", "ERR_INVALID_ARG_VALUE"].includes(error.code)) throw error;
    }
    return undefined;
  }
  const allowed = file => admitted(file) !== undefined;
  function real(file) {
    const resolved = admitted(file,true);
    return resolved && (fs.statSync(resolved).isDirectory() || allowed(file)) ? resolved : undefined;
  }
  const bytes = new Map();
  // The native host charges each input to its snapshot before the compiler sees it.
  function receive(length) {
    const buffer = Buffer.alloc(length);
    for (let offset = 0; offset < length;) {
      const n = fs.readSync(0, buffer, offset, length - offset, null);
      if (!n) throw new Error("snapshot input stopped");
      offset += n;
    }
    return buffer;
  }
  function readInput(file) {
    if (!scope) return fs.readFileSync(file);
    const target = admitted(file);
    if (!target) return undefined;
    if (!scope.snapshot || !inside(root, target)) return fs.readFileSync(target);
    const request = Buffer.from(JSON.stringify(path.relative(root, file).split(path.sep).join("/")) + "\n");
    for (let offset = 0; offset < request.length;) {
      offset += fs.writeSync(1, request, offset, request.length - offset);
    }
    return receive(receive(4).readUInt32LE());
  }
  let tsconfigBytes;
  try {
    tsconfigBytes = readInput(tsconfigPath);
    if (!tsconfigBytes) throw new Error("tsconfig is unavailable in the repository");
  } catch (error) {
    gap("tsconfig_unreadable", `${path.relative(root, tsconfigPath)}: ${error.code || error.message}`);
    return null;
  }
  out.provider = {
    typescript: ts.version, node: process.version,
    script_sha256: sha256(Buffer.concat(["provider", "project", "compiler", ...(scope ? ["imports", "installed", "runtime", "pages"] : [])]
      .map(name => fs.readFileSync(path.join(__dirname, name + ".cjs"))))),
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
  const readBytes = (file) => {
    file = path.resolve(file);
    if (bytes.has(file)) return bytes.get(file);
    let buffer;
    try { buffer = file === tsconfigPath ? tsconfigBytes : readInput(file); }
    catch (error) {
      if (scope && error.code !== "ENOENT" && error.code !== "ENOTDIR") throw error;
      return undefined;
    }
    if (!buffer) return undefined;
    digests.set(file, sha256(buffer));
    // The program already retains source text. Only page assembly needs raw source bytes.
    if (scope?.page_inputs.length || file.endsWith(".json")) bytes.set(file,buffer);
    return buffer;
  };
  const read = file => {
    const buffer = readBytes(file);
    return buffer && decode(buffer);
  };

  let selected;
  const bounded = !!scope;
  const safeDir = dir => {
    try { return inside(root, fs.realpathSync(dir)); } catch { return false; }
  };
  const sys = bounded ? { ...ts.sys, readFile: read,
    fileExists: file => allowed(file) && ts.sys.fileExists(file),
    directoryExists: dir => safeDir(dir) && ts.sys.directoryExists(dir),
    readDirectory: (dir, ...args) => safeDir(dir) ? ts.sys.readDirectory(dir, ...args).filter(allowed) : [],
  } : ts.sys;
  const config = ts.readConfigFile(tsconfigPath, read);
  if (config.error) { gap("tsconfig_unreadable", ts.flattenDiagnosticMessageText(config.error.messageText, "\n")); return null; }
  const parsed = ts.parseJsonConfigFileContent(config.config, sys, path.dirname(tsconfigPath), undefined, tsconfigPath);
  // A configuration that fails to load (a missing `extends`, an unknown option, no input file) leaves
  // the compiler on fallback settings. Facts of such a run are not those of the project: each error is
  // a gap and NO symbol is published (AD-3420).
  const configErrors = parsed.errors.filter((error) => !(scope?.tests.length) || ![18002, 18003].includes(error.code));
  function diagnostic(error) {
    // A Git comparison must give the same gap ID in both checkout directories.
    const message = ts.flattenDiagnosticMessageText(error.messageText, "\n");
    return "TS" + error.code + ": " + message.replaceAll(root.split(path.sep).join("/") + "/", "./");
  }
  for (const error of configErrors) gap("tsconfig_error", diagnostic(error));
  if (configErrors.length) return null;
  const options = { ...parsed.options, noEmit: true };
  const host = ts.createCompilerHost(options);
  host.readFile = read;
  /** @type {TS.CreateSourceFileOptions | undefined} */
  let parseOptions;
  if (bounded) {
    const parse = host.getSourceFile;
    host.getSourceFile = (file, options) => {
      // Share only project settings. The package format belongs to each installed file.
      if (!parseOptions && typeof options === "object") {
        const {languageVersion, setExternalModuleIndicator, jsDocParsingMode} = options;
        parseOptions = {languageVersion, setExternalModuleIndicator, jsDocParsingMode};
      }
      // The default host substitutes empty text after a read error. Refuse that program.
      try { return parse(file, options, message => { throw new Error(message); }); }
      catch (error) { if (error instanceof RangeError) Object.assign(error, {fileName: file}); throw error; }
    };
    host.fileExists = sys.fileExists;
    host.directoryExists = sys.directoryExists;
    host.readDirectory = sys.readDirectory;
  }
  const rel = (file) => path.relative(root, file).split(path.sep).join("/");
  const inProject = file => inside(root,file) && !rel(file).split("/").includes("node_modules");
  const excluded = new Set(scope?.excluded);
  const roots = new Set(scope?.roots.map(dir => path.resolve(root,dir)));
  function underRoots(file) {
    for (let dir = file; ; dir = path.dirname(dir)) {
      if (roots.has(dir)) return true;
      if (dir === root || dir === path.dirname(dir)) return false;
    }
  }
  const chosen = file => inProject(file) && underRoots(file) && !excluded.has(rel(file));
  if (scope) {
    selected = new Set(parsed.fileNames.filter(chosen));
    for (const test of scope.tests) {
      const file = path.resolve(root, test);
      if (!evidence.supportsTest(ts, file, options)) continue;
      if (!chosen(file) || !allowed(file)) { gap("index_input", "unavailable test: " + test); return null; }
      selected.add(file);
    }
    for (const file of selected) {
      if (!allowed(file)) { gap("index_input", "unavailable source: " + rel(file)); return null; }
    }
    if (!selected.size) {
      gap("empty_scope", excluded.size ? "No production source files in scope after the test exclusion" : "No TypeScript inputs under the scan roots");
      return null;
    }
  }
  const program = ts.createProgram({ rootNames: selected ? [...selected] : parsed.fileNames, options, host,
    projectReferences: parsed.projectReferences });
  // The compiler also reports missing type libraries, missing files and rootDir
  // boundaries here. These limit coverage but do not invalidate the options.
  for (const error of program.getOptionsDiagnostics()) {
    if (error.category !== ts.DiagnosticCategory.Error) continue;
    const input = [2688, 6053, 6059].includes(error.code);
    gap(input ? "compiler_input" : "tsconfig_error", diagnostic(error));
  }
  if (out.gaps.some(g => g.cause === "tsconfig_error")) return null;
  const files = program.getSourceFiles().filter(sf => {
    if (scope) return chosen(sf.fileName) && !program.isSourceFileDefaultLibrary(sf) && !(sf.flags & ts.NodeFlags.JsonFile);
    return inProject(sf.fileName) && !sf.isDeclarationFile;
  });
  if (scope) {
    const found = new Set(program.getSourceFiles().map(sf => path.resolve(sf.fileName)));
    for (const file of selected) if (!found.has(file)) {
      gap("input_not_read", "the compiler did not parse " + rel(file)); return null;
    }
    if (scope.depth) for (const source of files) {
      /** @type {[TS.Node, number][]} */
      const pending = [[source,0]];
      while (pending.length) {
        const [node,depth] = pending.pop();
        if (depth > scope.depth) { out.depth = rel(source.fileName); return null; }
        ts.forEachChild(node, child => { pending.push([child,depth+1]); });
      }
    }
  }
  const installedSources = new Set();
  if (scope) {
    // Compiler inclusion is material even in a package-manager directory under an architecture root.
    for (const file of parsed.fileNames) if (underRoots(file) && !inProject(file)) installedSources.add(rel(file));
    for (const source of program.getSourceFiles()) {
      if (underRoots(source.fileName) && !inProject(source.fileName) && inside(root,source.fileName)) {
        installedSources.add(rel(source.fileName));
      }
    }
  }
  const checker = program.getTypeChecker();
  return {program,parseOptions,checker,files,excluded,installedSources,sys,digests,selected,rel,inProject,inside,read,readBytes,real,allowed,host};
};
