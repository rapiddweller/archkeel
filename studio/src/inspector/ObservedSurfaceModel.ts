import type { Page } from "../studio-api.js";
import type { StudioItem } from "../studio-model.js";
import { isTypeShape, type TypeShape } from "../type-shape.js";
import { PAGE_SIZE, sectionState } from "./view-model.js";

enum Visibility {
  Public = "public",
  Package = "package",
  Private = "private",
}

enum VisibilityBasis {
  Declared = "declared",
  Convention = "convention",
}

enum Classifier {
  Function = "function",
  Method = "method",
  Class = "class",
  Enum = "enum",
  Protocol = "protocol",
  TypeAlias = "type_alias",
  Constant = "constant",
}

enum Group {
  Functions = "Functions",
  Enums = "Enums",
  Classes = "Structs and classes",
  Protocols = "Traits and protocols",
  Aliases = "Type aliases",
  Constants = "Constants",
  Other = "Other definitions",
  Unpublished = "Visibility not published",
}

type SurfaceGroup = { label: Group; total: number; items: StudioItem[] };
export type SignaturePart =
  | { kind: "syntax"; text: string }
  | { kind: "type"; text: string; target?: string };

export type SurfacePage =
  | { status: "notLoaded" }
  | { status: "loading" }
  | { status: "failed" }
  | { status: "loaded"; page: Page<StudioItem> };

function visibility(item: StudioItem): Visibility | null {
  const kind = item.visibility_detail?.kind;
  switch (kind) {
    case Visibility.Public:
    case Visibility.Package:
    case Visibility.Private:
      return kind;
    default:
      return null;
  }
}

export function visibilityLabel(detail: StudioItem["visibility_detail"]): string {
  if (!detail) return Group.Unpublished;
  const spelling = detail.spelling ?? detail.kind;
  switch (detail.basis) {
    case VisibilityBasis.Declared: return `written ${spelling}`;
    case VisibilityBasis.Convention: return `naming convention: ${spelling}`;
    default: return `${spelling} (${detail.basis})`;
  }
}

export function classifierLabel(item: StudioItem): string {
  const kind = item.class_kind ?? item.kind;
  if (item.language === "rust" && kind === Classifier.Protocol) return "trait";
  if (item.language === "rust" && kind === Classifier.Class) return "struct";
  if (kind === Classifier.TypeAlias) return "type alias";
  return kind;
}

function groupOf(item: StudioItem): Group {
  if (visibility(item) === null) return Group.Unpublished;
  switch (item.class_kind ?? item.kind) {
    case Classifier.Function:
    case Classifier.Method: return Group.Functions;
    case Classifier.Class: return Group.Classes;
    case Classifier.Enum: return Group.Enums;
    case Classifier.Protocol: return Group.Protocols;
    case Classifier.TypeAlias: return Group.Aliases;
    case Classifier.Constant: return Group.Constants;
    default: return Group.Other;
  }
}

export function enumMembers(item: StudioItem): string[] {
  return (item.class_kind ?? item.kind) === Classifier.Enum ? item.enum_members ?? [] : [];
}

export function isCallable(item: StudioItem): boolean {
  return item.kind === Classifier.Function || item.kind === Classifier.Method;
}

function shapeParts(shape: TypeShape, text?: string): SignaturePart[] {
  switch (shape.shape) {
    case "union": {
      const parts: SignaturePart[] = [];
      for (const [index, arm] of shape.arms.entries()) {
        if (index) parts.push({ kind: "syntax", text: " | " });
        parts.push(...shapeParts(arm));
      }
      return parts;
    }
    case "named": {
      const binding = shape.binding;
      return binding.binding === "defined"
        ? [{ kind: "type", text: text ?? shape.text, target: binding.target }]
        : [{ kind: "type", text: text ?? shape.text }];
    }
    case "nothing": return [{ kind: "type", text: text ?? "None" }];
    default: {
      const written = text ?? ("text" in shape ? shape.text : undefined);
      return written ? [{ kind: "type", text: written }] : [];
    }
  }
}

export function typeParts(text: string, shape: unknown): SignaturePart[] {
  const written: SignaturePart = { kind: "type", text };
  if (!isTypeShape(shape)) return [written];
  const parts = shapeParts(shape, text);
  if (parts.length === 0) return [written];
  if (shape.shape !== "union" || parts.map(part => part.text).join("") === text) return parts;
  return [written, { kind: "syntax", text: " (arms: " }, ...parts, { kind: "syntax", text: ")" }];
}

type Parameter = { name: string; annotation?: string | null; shape?: unknown };

export function signatureParts(item: StudioItem, withShapes = true): SignaturePart[] {
  if (!isCallable(item)) return [];
  const parts: SignaturePart[] = [{ kind: "syntax", text: item.parameters ? "(" : "(…" }];
  const parameters: readonly Parameter[] = item.parameters ?? [];
  for (const [index, parameter] of parameters.entries()) {
    if (index) parts.push({ kind: "syntax", text: ", " });
    parts.push({ kind: "syntax", text: parameter.name });
    if (parameter.annotation) {
      parts.push({ kind: "syntax", text: ": " },
        ...typeParts(parameter.annotation, withShapes ? parameter.shape : undefined));
    }
  }
  parts.push({ kind: "syntax", text: ")" });
  if (item.returns) {
    parts.push({ kind: "syntax", text: " -> " },
      ...typeParts(item.returns, withShapes ? item.returns_shape : undefined));
  }
  return parts;
}

export function signatureText(item: StudioItem): string {
  const name = item.display_name ?? item.name;
  return name + signatureParts(item, false).map(part => part.text).join("");
}

export function publishedDefinition(part: SignaturePart, known: ReadonlyMap<string, StudioItem>) {
  if (part.kind !== "type" || !part.target) return undefined;
  const item = known.get(part.target);
  if (!item || item.stub) return undefined;
  switch (item.class_kind ?? item.kind) {
    case Classifier.Function:
    case Classifier.Method:
    case Classifier.Class:
    case Classifier.Enum:
    case Classifier.Protocol:
    case Classifier.TypeAlias:
    case Classifier.Constant: return item;
    default: return undefined;
  }
}

export function surfaceRows(items: StudioItem[], query: string, includePackage: boolean, page: number) {
  const text = query.trim().toLowerCase();
  const groups = new Map<Group, StudioItem[]>();
  let loaded = 0;
  let matches = 0;
  for (const item of items) {
    const kind = visibility(item);
    if (kind === Visibility.Private || (kind === Visibility.Package && !includePackage)) continue;
    loaded++;
    if (!item.name.toLowerCase().includes(text) && !signatureText(item).toLowerCase().includes(text)) continue;
    matches++;
    const label = groupOf(item);
    const group = groups.get(label);
    if (group) group.push(item);
    else groups.set(label, [item]);
  }
  const visible: SurfaceGroup[] = [];
  const start = page * PAGE_SIZE;
  let offset = 0;
  for (const label of Object.values(Group)) {
    const group = groups.get(label);
    if (!group) continue;
    const items = group.slice(Math.max(0, start - offset), Math.max(0, start + PAGE_SIZE - offset));
    if (items.length) visible.push({ label, total: group.length, items });
    offset += group.length;
  }
  return { loaded, matches, groups: visible };
}

export function moduleState(result: SurfacePage) {
  if (result.status === "loading") return { label: "Loading…", reason: null };
  const page = result.status === "loaded" ? result.page : null;
  const missingVisibility = page?.items.some(item => visibility(item) === null);
  return sectionState({
    loaded: page !== null,
    loading: false,
    failed: result.status === "failed",
    count: page?.items.filter(item => {
      const kind = visibility(item);
      return kind === Visibility.Public || kind === Visibility.Package;
    }).length ?? null,
    hasMore: page?.next_cursor != null,
    complete: page?.coverage?.complete === true && page.coverage.truncated !== true,
    reason: missingVisibility ? "Some definitions have no published visibility." : null,
  });
}
