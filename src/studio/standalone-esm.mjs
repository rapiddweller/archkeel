// Adapt Ajv standalone JavaScript to the Studio module and state model.
import ts from "../../tools/browser-runtime/node_modules/typescript/lib/typescript.js";

export function standaloneEsm(code) {
  const source = ts.createSourceFile("validator.js", code, ts.ScriptTarget.ESNext, true);
  const edits = [];
  if (source.parseDiagnostics.length) throw new Error("Cannot parse Ajv standalone output");
  function replace(node, text) {
    edits.push({ start: node.getStart(source), end: node.end, text });
  }
  function visit(node) {
    if (ts.isVariableStatement(node) && node.declarationList.declarations.length === 1) {
      const [{ name, initializer }] = node.declarationList.declarations;
      if (ts.isIdentifier(name) && initializer && ts.isPropertyAccessExpression(initializer)) {
        const { expression, name: property } = initializer;
        if (property.text === "default" && ts.isCallExpression(expression) &&
            ts.isIdentifier(expression.expression) && expression.expression.text === "require") {
          const [specifier] = expression.arguments;
          if (node.parent !== source || expression.arguments.length !== 1 || !ts.isStringLiteral(specifier)) {
            throw new Error("Expected an Ajv module-level runtime helper with a literal specifier");
          }
          // Node gets the CommonJS exports object. The browser bundle can unwrap its default.
          const imported = `${name.text}Module`;
          replace(node,
            `import ${imported} from ${JSON.stringify(specifier.text + ".js")};` +
            `const ${name.text} = typeof ${imported} === "function" ? ${imported} : ${imported}.default;`);
          return;
        }
        if (/^evaluated\d+$/.test(name.text) && property.text === "evaluated" &&
            ts.isIdentifier(expression) && /^validate\d+$/.test(expression.text)) {
          // A validator owns its evaluated state for each call. Publish it for Ajv's reference checks.
          replace(node, `const ${name.text} = { ...${initializer.getText(source)} }; ${initializer.getText(source)} = ${name.text};`);
          return;
        }
      }
    }
    if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken &&
        ts.isPropertyAccessExpression(node.left) && ts.isIdentifier(node.left.expression) &&
        node.left.expression.text === "vErrors" && node.left.name.text === "length") {
      // Ajv restores the saved count after a branch succeeds. The stack only grows between saves.
      if (!ts.isIdentifier(node.right) || !/^_errs\d+$/.test(node.right.text)) {
        throw new Error("Expected a saved Ajv error count");
      }
      replace(node, `vErrors = vErrors.slice(0, ${node.right.text})`);
      return;
    }
    if (ts.isIdentifier(node) && node.text === "require") {
      throw new Error("Unexpected require in Ajv standalone output");
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
  for (const { start, end, text } of edits.reverse()) {
    code = code.slice(0, start) + text + code.slice(end);
  }
  return code;
}
