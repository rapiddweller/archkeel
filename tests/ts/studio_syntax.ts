// Reads the syntax of a Studio source file with the TypeScript compiler API, so that the Python tests do not
// match one spelling of a quote. Usage: node studio_syntax.cjs <command> <file> [name]. It prints one JSON value.
import ts from "typescript";
import { readFileSync } from "node:fs";

const [command, file, name] = process.argv.slice(2);
const source = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);

const text = (node: ts.Node | undefined): string | null =>
  node && (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) ? node.text : null;

function visit(node: ts.Node, found: (node: ts.Node) => void): void {
  found(node);
  ts.forEachChild(node, child => visit(child, found));
}

// `unreadable` counts every item that the reader cannot turn into a string. A test must require it to be 0.
const names: string[] = [];
let unreadable = 0;
const take = (value: string | null) => { if (value === null) unreadable += 1; else names.push(value); };

if (command === "operations") {
  visit(source, node => {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === "request") {
      take(text(node.arguments[0]));
    }
  });
} else if (command === "imports") {
  for (const statement of source.statements) {
    if (!ts.isImportDeclaration(statement) && !ts.isExportDeclaration(statement)) continue;
    const specifier = text(statement.moduleSpecifier);
    if (specifier === null || !specifier.startsWith("./")) continue;
    const clause = ts.isImportDeclaration(statement) ? statement.importClause : undefined;
    const bindings = clause?.namedBindings;
    const typeOnly = ts.isImportDeclaration(statement)
      ? clause?.isTypeOnly === true || (clause?.name === undefined && bindings !== undefined &&
        ts.isNamedImports(bindings) && bindings.elements.length > 0 && bindings.elements.every(item => item.isTypeOnly))
      : statement.isTypeOnly;
    if (!typeOnly) names.push(specifier.replace(/^\.\//, "").replace(/\.js$/, ""));
  }
} else if (command === "union") {
  const alias = source.statements.find((item): item is ts.TypeAliasDeclaration =>
    ts.isTypeAliasDeclaration(item) && item.name.text === name);
  const members = alias ? (ts.isUnionTypeNode(alias.type) ? alias.type.types : [alias.type]) : [];
  if (!alias) unreadable += 1;
  for (const member of members) take(ts.isLiteralTypeNode(member) ? text(member.literal) : null);
} else if (command === "record") {
  let object: ts.ObjectLiteralExpression | undefined;
  visit(source, node => {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.name.text === name &&
        node.initializer && ts.isObjectLiteralExpression(node.initializer)) object = node.initializer;
  });
  if (!object) unreadable += 1;
  for (const property of object?.properties ?? []) {
    if (ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property)) {
      take(ts.isIdentifier(property.name) ? property.name.text : text(property.name));
    } else unreadable += 1;
  }
} else {
  throw new Error(`Unknown command ${command}`);
}
process.stdout.write(JSON.stringify({ names, unreadable }));
