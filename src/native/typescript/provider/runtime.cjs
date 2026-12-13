// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

"use strict";
/** @import * as TS from "typescript" */
const evidence = require("./compiler.cjs");

const windowNames = new Set(["window", "globalThis", "self", "frames", "top", "parent", "opener", "global"]);
const globalReads = new Set(["window", "globalThis", "self", "global"]);
const reflective = new Map([
  ["Object", new Set(["assign", "defineProperty", "defineProperties", "setPrototypeOf"])],
  ["Reflect", new Set(["set", "defineProperty", "setPrototypeOf"])],
]);

/** @param {TS.SourceFile} source */
function placeOf(node, source, relative) {
  const start = node.getStart(source);
  const end = node.getEnd();
  const loc = source.getLineAndCharacterOfPosition(start);
  return { file: relative(source.fileName), line: loc.line + 1, column: loc.character + 1,
    end_line: source.getLineAndCharacterOfPosition(end).line + 1,
    excerpt: Array.from(source.text.slice(start, Math.min(end, start + 800))).slice(0, 400).join("") };
}

/** @param {typeof TS} ts */
function itemKind(ts, node) {
  // These names are part of existing operation anchors in contracts.
  if (ts.isClassDeclaration(node)) return "class_declaration";
  if (ts.isClassExpression(node)) return "class";
  if (ts.isFunctionDeclaration(node)) return node.asteriskToken ? "generator_function_declaration" : "function_declaration";
  if (ts.isFunctionExpression(node)) return node.asteriskToken ? "generator_function" : "function_expression";
  if (ts.isArrowFunction(node)) return "arrow_function";
  if (ts.isMethodDeclaration(node) || ts.isAccessor(node) || ts.isConstructorDeclaration(node)) return "method_definition";
  if (ts.isModuleDeclaration(node)) return "internal_module";
  return null;
}

/** @param {typeof TS} ts */
function operationOf(ts, node, relative) {
  const source = node.getSourceFile();
  const items = [];
  for (let at = node; at && at !== source; at = at.parent) {
    const kind = itemKind(ts, at);
    if (!kind) continue;
    const name = at.name || (ts.isVariableDeclaration(at.parent) && at.parent.name);
    items.push([kind, name ? name.getText(source) : ts.isConstructorDeclaration(at) ? "constructor" : ""]);
  }
  return { place: placeOf(node, source, relative), expression: node.getText(source), items: items.reverse(),
    start: node.getStart(source), end: node.getEnd() };
}

/** @param {typeof TS} ts @param {TS.TypeChecker} checker @param {TS.SourceFile} source */
function httpGets(ts, checker, source, relative) {
  const [statement, ...functions] = source.statements;
  if (!statement || !ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) return [];
  const builtin = statement.moduleSpecifier.text;
  if (builtin !== "node:http" && builtin !== "node:https") return [];
  const clause = statement.importClause;
  const bindings = clause?.namedBindings;
  if (!bindings || clause.name || clause.isTypeOnly || !ts.isNamedImports(bindings) || bindings.elements.length !== 1) return [];
  const [binding] = bindings.elements;
  if (binding.isTypeOnly || (binding.propertyName || binding.name).text !== "get") return [];
  const imported = checker.getSymbolAtLocation(binding.name);
  if (!imported || imported.declarations?.length !== 1 || imported.declarations[0] !== binding) return [];
  const observations = [];
  for (const fn of functions) {
    if (!ts.isFunctionDeclaration(fn) || !fn.name || fn.parameters.length || fn.body?.statements.length !== 1) return [];
    const [ret] = fn.body.statements;
    const call = ts.isReturnStatement(ret) && ret.expression;
    if (!call || !ts.isCallExpression(call) || call.questionDotToken || !ts.isIdentifier(call.expression)
        || checker.getSymbolAtLocation(call.expression) !== imported) return [];
    const [arg] = call.arguments;
    const scheme = builtin === "node:http" ? "http://" : "https://";
    const url = call.arguments.length === 1 && ts.isStringLiteral(arg) && arg.text.startsWith(scheme) ? arg.text : null;
    observations.push({ caller: fn.name.text, call: placeOf(call, source, relative),
      import: placeOf(statement, source, relative), url });
  }
  return observations;
}

/** @param {typeof TS} ts @param {TS.SourceFile} source */
function boundedWrapper(ts, source, ranges) {
  const top = source.statements;
  if (top.length === 2 && !["\"use strict\";", "'use strict';"].includes(top[0].getText(source))) return false;
  const last = top.at(-1);
  if (!last || top.length > 2 || !ts.isExpressionStatement(last)) return false;
  const call = last.expression;
  if (!ts.isCallExpression(call) || call.questionDotToken || call.arguments.length || !ts.isParenthesizedExpression(call.expression)) return false;
  const fn = call.expression.expression;
  if (!ts.isFunctionExpression(fn) || fn.parameters.length || fn.asteriskToken
      || (ts.getCombinedModifierFlags(fn) & ts.ModifierFlags.Async)) return false;
  let part = 0;
  return fn.body.statements.every((node) => {
    const start = node.getStart(source);
    while (part < ranges.length && start >= ranges[part][1]) part++;
    return part < ranges.length && start >= ranges[part][0] && node.end <= ranges[part][1];
  });
}

/**
 * @param {{ts: typeof TS, checker: TS.TypeChecker, source: TS.SourceFile, relative: (file:string)=>string,
 *   page?: {module:boolean, ranges?:number[][]}}} context
 */
function runtime({ ts, checker, source, relative, page }) {
  const kinds = ts.SyntaxKind;
  const effects = [];
  const parseFailed = evidence.parseFailed(source);
  const http_gets = page || parseFailed ? [] : httpGets(ts, checker, source, relative);
  const valid = !parseFailed && (!page || page.module || !ts.isExternalModule(source))
    && (!page?.ranges || boundedWrapper(ts, source, page.ranges));
  if (!valid || source.isDeclarationFile) return { ...(page ? { valid } : {}), effects, http_gets };

  const unwrap = (node) => {
    while (node && (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isTypeAssertionExpression(node)
      || ts.isNonNullExpression(node) || ts.isSatisfiesExpression(node))) node = node.expression;
    return node;
  };
  const member = (node) => ts.isPropertyAccessExpression(node) ? node.name.text
    : ts.isElementAccessExpression(node) && ts.isStringLiteralLike(node.argumentExpression) ? node.argumentExpression.text : null;
  const receiver = (node) => ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node) ? unwrap(node.expression) : null;
  const symbol = (node) => checker.getSymbolAtLocation(node);
  const declarations = (node) => evidence.declarations(ts, symbol(node));
  const local = (node) => ts.isIdentifier(node) && declarations(node).some((d) => d.getSourceFile() === source);
  function createsLoader(callee, object) {
    const namespace = object && member(callee) === "createRequire";
    const binding = namespace ? object : callee;
    if (!ts.isIdentifier(binding)) return false;
    return declarations(binding).some(d => {
      if (namespace) {
        if (!ts.isNamespaceImport(d) && !ts.isImportClause(d)) return false;
      } else if (!ts.isImportSpecifier(d) || d.isTypeOnly || (d.propertyName || d.name).text !== "createRequire") {
        return false;
      }
      const statement = ts.findAncestor(d, ts.isImportDeclaration);
      const specifier = statement && ts.isImportDeclaration(statement) && statement.moduleSpecifier;
      return specifier && ts.isStringLiteral(specifier) && !statement.importClause.isTypeOnly
        && (specifier.text === "node:module" || specifier.text === "module");
    });
  }
  const free = (node) => ts.isIdentifier(node) && !local(node);
  const fresh = (node) => !!node && (ts.isObjectLiteralExpression(node) || ts.isArrayLiteralExpression(node)
    || ts.isArrowFunction(node) || ts.isFunctionExpression(node) || ts.isClassExpression(node));
  const assigned = new Set();
  const evalScopes = new Set();
  const enclosingScope = new Map();
  const writes = [];
  const calls = [];
  const access = [];
  const covered = [];
  function collect(node, scope, inWith) {
    if (ts.isFunctionLike(node)) {
      enclosingScope.set(node, scope);
      scope = node;
    }
    const loop = ts.isForInStatement(node) || ts.isForOfStatement(node);
    let target;
    let scriptVar = false;
    if (ts.isBinaryExpression(node) && node.operatorToken.kind >= kinds.FirstAssignment
        && node.operatorToken.kind <= kinds.LastAssignment) target = node.left;
    else if ((ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node))
        && (node.operator === kinds.PlusPlusToken || node.operator === kinds.MinusMinusToken)) target = node.operand;
    else if (loop) {
      if (!ts.isVariableDeclarationList(node.initializer)) target = node.initializer;
      else if (!page?.module && !ts.isExternalModule(source) && scope === source
          && !(node.initializer.flags & ts.NodeFlags.BlockScoped)) {
        [target] = node.initializer.declarations.map((d) => d.name);
        scriptVar = true;
      }
    }
    if (target) {
      markAssigned(unwrap(target));
      writes.push({ node: loop ? target : node, target: unwrap(target), scope, inWith, loop, scriptVar });
    }
    if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
      calls.push({ node, scope, inWith });
      const callee = unwrap(node.expression);
      if (ts.isCallExpression(node) && ts.isIdentifier(callee) && callee.text === "eval") evalScopes.add(scope);
    }
    if (ts.isIdentifier(node) && globalReads.has(node.text)
        && evidence.isReadName(ts, node)) {
      /** @type {TS.Node} */
      let use = node;
      while (use.parent && unwrap(use.parent) === node) use = use.parent;
      if (!use.parent || !ts.isTypeOfExpression(use.parent)) access.push(node);
    }
    ts.forEachChild(node, (child) => collect(child, scope, inWith || (ts.isWithStatement(node) && node.statement === child)));
  }
  function markAssigned(target) {
    if (ts.isIdentifier(target)) {
      const binding = symbol(target);
      if (binding) assigned.add(binding);
    } else if (ts.isObjectLiteralExpression(target)) {
      for (const p of target.properties) {
        if (ts.isShorthandPropertyAssignment(p)) {
          const binding = checker.getShorthandAssignmentValueSymbol(p);
          if (binding) assigned.add(binding);
        } else if (ts.isPropertyAssignment(p)) markAssigned(unwrap(p.initializer));
        else if (ts.isSpreadAssignment(p)) markAssigned(unwrap(p.expression));
      }
    } else if (ts.isArrayLiteralExpression(target)) {
      for (const value of target.elements) markAssigned(unwrap(ts.isSpreadElement(value) ? value.expression : value));
    } else if (ts.isBinaryExpression(target) && target.operatorToken.kind === kinds.EqualsToken) markAssigned(unwrap(target.left));
  }
  function uniqueBinding(node) {
    const binding = symbol(node);
    if (!binding || assigned.has(binding)) return null;
    const declared = declarations(node);
    if (declared.length !== 1) return null;
    const [decl] = declared;
    return decl.getSourceFile() === source ? decl : null;
  }
  function freshBinding(node) {
    const decl = uniqueBinding(node);
    return decl && (ts.isFunctionDeclaration(decl) || ts.isClassDeclaration(decl)
      || (ts.isVariableDeclaration(decl) && fresh(unwrap(decl.initializer))));
  }
  function reactRef(node) {
    const decl = uniqueBinding(node);
    if (!decl || !ts.isVariableDeclaration(decl) || !(decl.parent.flags & ts.NodeFlags.Const)) return false;
    const init = unwrap(decl.initializer);
    if (!init || !ts.isCallExpression(init) || init.questionDotToken) return false;
    const callee = unwrap(init.expression);
    const namespace = ts.isPropertyAccessExpression(callee) && callee.name.text === "useRef";
    const imported = uniqueBinding(namespace ? callee.expression : callee);
    if (!imported || ts.isImportSpecifier(imported) && imported.isTypeOnly) return false;
    let clause;
    if (namespace && ts.isNamespaceImport(imported)) clause = imported.parent;
    else if (namespace && ts.isImportClause(imported)) clause = imported;
    else if (!namespace && ts.isImportSpecifier(imported) && (imported.propertyName || imported.name).text === "useRef") clause = imported.parent.parent;
    return clause && !clause.isTypeOnly && ts.isImportDeclaration(clause.parent) && ts.isStringLiteral(clause.parent.moduleSpecifier)
      && clause.parent.moduleSpecifier.text === "react";
  }
  function windowChain(node) {
    while (receiver(node) && windowNames.has(member(node))) node = receiver(node);
    return free(node) && windowNames.has(node.text);
  }
  function effect(kind, node, target, exact = true) {
    effects.push({ kind, operation: operationOf(ts, node, relative), exact });
    covered.push(page ? node : target);
  }
  const opaqueScopes = new Map();
  function opaque(entry) {
    if (entry.inWith) return true;
    if (!evalScopes.size) return false;
    const visited = [];
    let scope = entry.scope;
    while (scope && !opaqueScopes.has(scope) && !evalScopes.has(scope)) {
      visited.push(scope);
      scope = enclosingScope.get(scope);
    }
    const result = evalScopes.has(scope) || opaqueScopes.get(scope) === true;
    for (const visitedScope of visited) opaqueScopes.set(visitedScope, result);
    return result;
  }
  function reflect(node, callee) {
    const object = receiver(callee);
    if (!object) return null;
    const method = member(callee);
    const getter = method === "__defineGetter__" || method === "__defineSetter__";
    let target = object;
    if (!getter) {
      const owner = ts.isIdentifier(object) ? object.text : receiver(object) && windowChain(receiver(object)) ? member(object) : null;
      if (!reflective.get(owner)?.has(method)) return null;
      if (local(object)) return freshBinding(object) ? null : { target: node, uncertain: true };
      target = unwrap(node.arguments[0]);
      if (!target) return null;
    }
    if (fresh(target) || (local(target) && freshBinding(target))) return null;
    if (!free(target)) return { target: node, uncertain: true };
    if (!getter && (method === "assign" || method === "defineProperties")
        && node.arguments.slice(1).every((arg) => ts.isObjectLiteralExpression(unwrap(arg)) && !unwrap(arg).properties.length)) return null;
    return { target, uncertain: false };
  }
  function isFunctionValue(node) {
    if (ts.isFunctionExpression(node) || ts.isArrowFunction(node)) return true;
    if (!ts.isIdentifier(node)) return false;
    const decl = uniqueBinding(node);
    if (!decl) return false;
    if (ts.isFunctionDeclaration(decl)) return !!decl.body;
    const init = ts.isVariableDeclaration(decl) && unwrap(decl.initializer);
    return !!init && (ts.isFunctionExpression(init) || ts.isArrowFunction(init));
  }

  collect(source, source, false);
  if (!page) for (const statement of source.statements) {
    if (!ts.isExportAssignment(statement) || !statement.isExportEquals) continue;
    const value = statement.expression;
    const known = ts.isIdentifier(value) && declarations(value).some((declaration) =>
      declaration.getSourceFile() === source && !ts.isImportSpecifier(declaration)
      && !ts.isImportClause(declaration) && !ts.isNamespaceImport(declaration)
      && !ts.isImportEqualsDeclaration(declaration));
    if (!known) effect("export", statement, statement);
  }
  if (!page?.module && !ts.isExternalModule(source)) for (const statement of source.statements) {
    if (ts.isVariableStatement(statement) && !ts.getModifiers(statement)?.some(m => m.kind === kinds.DeclareKeyword)) {
      for (const decl of statement.declarationList.declarations) effect("write", decl, decl);
    } else if ((ts.isFunctionDeclaration(statement) && statement.body) || ts.isClassDeclaration(statement)
        || ts.isEnumDeclaration(statement) || ts.isModuleDeclaration(statement)) {
      if (!(ts.getCombinedModifierFlags(statement) & ts.ModifierFlags.Ambient)) effect("write", statement, statement);
    }
  }
  for (const entry of writes) {
    const { node, target, loop, scriptVar } = entry;
    let root = target;
    while (receiver(root)) root = receiver(root);
    const destructured = ts.isObjectLiteralExpression(target) || ts.isArrayLiteralExpression(target)
      || ts.isObjectBindingPattern(target) || ts.isArrayBindingPattern(target);
    const unprovenLoop = loop && !scriptVar && (!ts.isIdentifier(root) || (root !== target && local(root)));
    const unprovenLocal = root !== target && local(root) && (receiver(target) !== root || !freshBinding(root))
      && !(ts.isPropertyAccessExpression(target) && target.name.text === "current" && receiver(target) === root && reactRef(root));
    const uncertain = opaque(entry) || destructured || unprovenLoop || unprovenLocal
      || (scriptVar && node.parent.parent.parent !== source);
    if (uncertain) effect("dynamic", node, target, !page || !!page.ranges);
    else if (scriptVar || (free(root) && (root === target || !windowChain(target)))) effect("write", node, target);
  }
  for (const entry of calls) {
    const { node } = entry;
    const callee = unwrap(node.expression);
    const object = receiver(callee);
    const name = ts.isIdentifier(callee) ? callee.text : object && windowChain(object) ? member(callee) : null;
    const arg = unwrap(node.arguments?.[0]);
    if (createsLoader(callee, object) || (ts.isCallExpression(node) && ts.isIdentifier(callee) && name === "eval") || name === "Function"
        || ((name === "setTimeout" || name === "setInterval") && arg && !isFunctionValue(arg))
        || (object && ts.isIdentifier(object) && object.text === "document" && ["write", "writeln"].includes(member(callee)))) {
      effect("dynamic", node, callee);
    } else if (ts.isCallExpression(node)) {
      const found = reflect(node, callee);
      if (found) {
        const uncertain = found.uncertain || opaque(entry);
        effect(uncertain ? "dynamic" : "write", node, found.target, !page || !!page.ranges || !uncertain);
      }
    }
  }
  // Sweep intervals once so many writes and global reads do not multiply work.
  covered.sort((a, b) => a.pos - b.pos);
  let next = 0;
  let end = 0;
  for (const node of access) {
    while (next < covered.length && covered[next].pos <= node.pos) end = Math.max(end, covered[next++].end);
    if (end < node.end) effects.push({ kind: page?.ranges ? "unresolved_dispatch" : "unresolved",
      operation: operationOf(ts, node, relative), exact: false });
  }
  return { ...(page ? { valid } : {}), effects, http_gets };
}

module.exports = runtime;
module.exports.operationOf = operationOf;
