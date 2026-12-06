// The subset of the proposed `archkeel-contract-6` grammar that the prototype reads and
// writes. The authority is docs/review/contract-minimal/contract.schema.json; every
// edit is validated against it (validate.ts). Keys this file does not name (rules,
// scan, declarations, modules, binding) are kept untouched in the document.

export type TypeExpr =
  | string
  | { optional: TypeExpr }
  | { list: TypeExpr }
  | { map: [TypeExpr, TypeExpr] }
  | { result: [TypeExpr, TypeExpr] }
  | { tuple: TypeExpr[] };

export type Lifecycle = 'planned';

export interface Parameter {
  name: string;
  type: TypeExpr;
  omittable?: boolean;
}

export interface Signature {
  parameters: Parameter[];
  returns: TypeExpr;
}

export interface Operation {
  name: string;
  binding?: string;
  lifecycle?: Lifecycle;
  async?: boolean;
  signature?: Signature;
  errors?: TypeExpr[];
}

export interface Interface {
  id: string;
  operations: Operation[];
}

export type Field = Parameter;
export type EnumValue = string | { name: string; fields: Field[] };

interface TypeBase {
  name: string;
  binding?: string;
  lifecycle?: Lifecycle;
  methods?: Operation[];
}
export type DataType =
  | (TypeBase & { kind: 'record'; fields: Field[] })
  | (TypeBase & { kind: 'enumeration'; values: EnumValue[] })
  | (TypeBase & { kind: 'opaque' });

export interface Use {
  type: string;
  members: string[];
}

export interface Grant {
  component: string;
  rationale: string;
  through: string[];
  decided_by?: 'architect' | 'agent';
  lifecycle?: Lifecycle;
  obligation?: 'required';
  uses?: Use[];
  modules?: string[];
}

export interface ContractNode {
  schema: 'archkeel-contract-6';
  id: string;
  responsibilities: string[];
  forbidden_responsibilities?: string[];
  layer?: string;
  lifecycle?: Lifecycle;
  decided_by?: 'architect' | 'agent';
  provides?: Interface[];
  types?: DataType[];
  requires?: Grant[];
  [kept: string]: unknown;
}

export interface LayoutFile {
  schema: 'archkeel-layout-1';
  positions: { id: string; x: number; y: number }[];
}

/** A contract tree as it is on disk: directory path ('' = repository root) to document. */
export interface ContractFiles {
  nodes: Record<string, ContractNode>;
  layouts: Record<string, LayoutFile>;
}

export const BUILTIN_TYPES = ['bool', 'integer', 'number', 'text', 'bytes', 'unit'] as const;
