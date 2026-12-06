import Ajv2020 from 'ajv/dist/2020';
import type { ErrorObject, ValidateFunction } from 'ajv';
import schema from '../../../../docs/review/contract-minimal/contract.schema.json';
import { BUILTIN_TYPES, type ContractFiles, type Operation, type TypeExpr } from './model';
import { allGrants, buildTree, resolveType, type Tree } from './tree';
import { typeNames } from './typeexpr';

// Structural check: the generated review schema itself (ajv, no second copy).
// Semantic check: a small part of the x-semantic list (SM1, SM2, SM3, SM6, SM8, SM9).
// It is a prototype aid, not Core: Core and Eval stay the only authority.

export interface Problem {
  file: string;
  message: string;
}

const ajv = new Ajv2020({ strict: false, validateFormats: false, allErrors: true });
ajv.addSchema(schema);
const entry = (name: string): ValidateFunction => ajv.getSchema(`${schema.$id}#/$defs/${name}`)!;
const rootNode = entry('RootNode');
const childNode = entry('ChildNode');
const layoutFile = entry('LayoutFile');

const fileOf = (dir: string, name = '.archkeel.json') => (dir === '' ? name : `${dir}/${name}`);
const describe = (errors: ErrorObject[] | null | undefined) =>
  (errors ?? []).filter((e) => e.keyword !== 'anyOf' && e.keyword !== 'oneOf').slice(0, 3)
    .map((e) => `${e.instancePath || '/'} ${e.message ?? ''}`);

export function validateStructure(files: ContractFiles): Problem[] {
  const out: Problem[] = [];
  for (const [dir, doc] of Object.entries(files.nodes)) {
    const check = dir === '' ? rootNode : childNode;
    if (!check(doc)) describe(check.errors).forEach((message) => out.push({ file: fileOf(dir), message }));
  }
  for (const [dir, layout] of Object.entries(files.layouts)) {
    if (!layoutFile(layout)) describe(layoutFile.errors).forEach((message) => out.push({ file: fileOf(dir, '.archkeel.layout.json'), message }));
  }
  return out;
}

function operationTypes(op: Operation): TypeExpr[] {
  return [...(op.signature?.parameters.map((p) => p.type) ?? []), ...(op.signature ? [op.signature.returns] : []), ...(op.errors ?? [])];
}

function semantic(tree: Tree, files: ContractFiles): Problem[] {
  const out: Problem[] = [];
  const builtins = new Set<string>(BUILTIN_TYPES);
  for (const n of tree.byId.values()) {
    const file = fileOf(n.dir);
    const granted = new Set((n.doc.requires ?? []).map((g) => g.component));
    const checkType = (t: TypeExpr, where: string) => {
      for (const name of typeNames(t)) {
        if (builtins.has(name)) continue;
        if (!resolveType(tree, n.id, name)) out.push({ file, message: `SM6 ${where}: type "${name}" is not declared` });
        const dot = name.indexOf('.');
        if (dot > 0 && name.slice(0, dot) !== n.id && !granted.has(name.slice(0, dot))) {
          out.push({ file, message: `SM8 ${where}: names a type of "${name.slice(0, dot)}" without a grant` });
        }
      }
    };
    for (const i of n.doc.provides ?? []) for (const op of i.operations) operationTypes(op).forEach((t) => checkType(t, `${i.id}.${op.name}`));
    for (const t of n.doc.types ?? []) {
      if (t.kind === 'record') t.fields.forEach((f) => checkType(f.type, `${t.name}.${f.name}`));
      if (t.kind === 'enumeration') t.values.forEach((v) => typeof v !== 'string' && v.fields.forEach((f) => checkType(f.type, `${t.name}.${v.name}`)));
      (t.methods ?? []).forEach((m) => operationTypes(m).forEach((x) => checkType(x, `${t.name}.${m.name}`)));
    }
  }
  for (const { consumer, provider, grant } of allGrants(tree)) {
    const file = fileOf(tree.byId.get(consumer)!.dir);
    const p = tree.byId.get(provider);
    if (!p) {
      out.push({ file, message: `SM2 requires "${provider}", which is not declared` });
      continue;
    }
    if (provider === consumer) out.push({ file, message: 'SM2 a component cannot require itself' });
    for (const ref of grant.through) {
      const [iface, op] = ref.split('.');
      if (!p.doc.provides?.some((i) => i.id === iface && i.operations.some((o) => o.name === op))) {
        out.push({ file, message: `SM3 through "${ref}" is not an operation of "${provider}"` });
      }
    }
  }
  const seen = new Map<string, string>();
  for (const [dir, doc] of Object.entries(files.nodes)) {
    const other = seen.get(doc.id);
    if (other !== undefined) out.push({ file: fileOf(dir), message: `SM1 id "${doc.id}" is also used in ${fileOf(other)}` });
    seen.set(doc.id, dir);
  }
  for (const [dir, layout] of Object.entries(files.layouts)) {
    for (const p of layout.positions) {
      if (!tree.byId.has(p.id)) out.push({ file: fileOf(dir, '.archkeel.layout.json'), message: `SM9 position names an unknown component "${p.id}"` });
    }
  }
  return out;
}

export function validate(files: ContractFiles): Problem[] {
  const structural = validateStructure(files);
  try {
    return [...structural, ...semantic(buildTree(files), files)];
  } catch (e) {
    return [...structural, { file: '.archkeel.json', message: e instanceof Error ? e.message : String(e) }];
  }
}
