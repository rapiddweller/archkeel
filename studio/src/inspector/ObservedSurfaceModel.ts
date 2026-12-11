import type { Page } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import type { TypeShape } from "../model/type-shape.js";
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
type SignaturePart =
  | { kind: "syntax"; text: string }
  | { kind: "type"; text: string; shape?: TypeShape };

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

export function attributeCoverage(item: StudioItem): string {
  const rows = item.member_inventories?.filter(row => row.kind === "attribute");
  if (rows?.length !== 1) return "UNKNOWN";
  const { status, reason } = rows[0];
  if (status === "complete") return "complete";
  if (status === "partial") return reason ? `partial · ${reason}` : "partial";
  return "UNKNOWN";
}

export function classifierLabel(item: StudioItem): string {
  const kind = item.class_kind ?? item.kind;
  if (item.language === "rust" && item.class_kind === Classifier.Protocol) return "trait";
  if (item.language === "rust" && item.class_kind === Classifier.Class) return "struct";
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

export function isTypeDefinition(item: StudioItem): boolean {
  const kind = item.class_kind ?? item.kind;
  return kind === Classifier.Class || kind === Classifier.Enum ||
    kind === Classifier.Protocol || kind === Classifier.TypeAlias;
}

export function signatureParts(item: StudioItem): SignaturePart[] {
  if (!isCallable(item)) return [];
  const parts: SignaturePart[] = [{ kind: "syntax", text: item.parameters ? "(" : "(…" }];
  for (const [index, parameter] of (item.parameters ?? []).entries()) {
    if (index) parts.push({ kind: "syntax", text: ", " });
    parts.push({ kind: "syntax", text: parameter.name });
    if (parameter.annotation) {
      parts.push({ kind: "syntax", text: ": " },
        { kind: "type", text: parameter.annotation, shape: parameter.shape });
    }
  }
  parts.push({ kind: "syntax", text: ")" });
  if (item.returns) {
    parts.push({ kind: "syntax", text: " -> " },
      { kind: "type", text: item.returns, shape: item.returns_shape });
  }
  return parts;
}

export function signatureText(item: StudioItem): string {
  const name = item.display_name ?? item.name;
  return name + signatureParts(item).map(part => part.text).join("");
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
