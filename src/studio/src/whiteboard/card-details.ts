import { classifierLabel, type StudioItem } from "../model/studio-model.js";

export { classifierLabel };

export const languages = new Map([
  ["python", ["Py", "Python"]], ["typescript", ["TS", "TypeScript"]],
  ["rust", ["Rust", "Rust"]], ["dart", ["Da", "Dart"]],
]);

export function languageName(language: string) {
  return languages.get(language.toLowerCase())?.[1] ?? language;
}

export const metricColors = {
  normal: "var(--pass-text)", warning: "var(--unknown-text)", high: "var(--accent-text)",
  critical: "var(--fail-text)", unknown: "var(--ink-muted)",
};

export function metricLabel(metric: NonNullable<StudioItem["physical_lines"]>, unit: string) {
  const count = metric.lower_bound ? `≥${metric.count}` : metric.count;
  return `${count} ${unit}${metric.count === 1 && !metric.lower_bound ? "" : "s"}`;
}

export function publicCount(item: StudioItem) {
  return item.public_names?.length ?? item.public?.length;
}

export function canExpandInPlace(item: StudioItem, outside: boolean): boolean {
  if (outside) return false;
  if (item.kind !== "component" && item.kind !== "part" && item.kind !== "directory") return false;
  return item.has_children === true
    || (item.direct_child_count ?? 0) > 0
    || (item.module_count ?? 0) > 0
    || (item.direct_module_count ?? 0) > 0
    || item.collapsed === true;
}

export function parentFileCounts(item: StudioItem): string | null {
  const direct = item.direct_module_count;
  const total = item.module_count;
  if (direct == null && total == null) return null;
  const parts: string[] = [];
  if (direct !== undefined) {
    parts.push(direct === null ? "direct: not measured" : `${direct.toLocaleString()} direct`);
  }
  if (total !== undefined) {
    parts.push(total === null ? "subtree: not measured" : `${total.toLocaleString()} including children`);
  }
  return parts.length ? parts.join(" · ") : null;
}

export function componentCountDetails(item: StudioItem): string[] {
  const { direct_module_count: direct, module_count: subtree, direct_child_count: children } = item;
  if (direct === undefined && children === undefined) {
    if (subtree === null) return ["not measured"];
    if (subtree === undefined) return [];
    return [`${subtree} subtree`];
  }
  const parts: string[] = [];
  if (direct !== undefined) {
    parts.push(direct === null ? "direct: not measured" : `${direct} direct`);
  }
  if (subtree !== undefined) {
    parts.push(subtree === null ? "subtree: not measured" : `${subtree} subtree`);
  }
  if (children !== undefined) {
    parts.push(children === null ? "subcomponents: not measured"
      : `${children} ${children === 1 ? "subcomponent" : "subcomponents"}`);
  }
  return parts;
}

export function scopeModuleSummary(
  owner: StudioItem | undefined,
  shownCount: number,
  options: { complete: boolean; filtered?: boolean },
): string | null {
  if (!owner || owner.kind !== "component") return null;
  const { direct_module_count: direct, module_count: subtree } = owner;
  if (direct === undefined && subtree === undefined) return null;
  const parts: string[] = [];
  if (!options.complete || options.filtered) {
    parts.push(`${shownCount.toLocaleString()} shown`);
  }
  if (direct !== undefined) {
    parts.push(direct === null ? "direct: not measured" : `${direct.toLocaleString()} direct`);
  }
  if (subtree !== undefined) {
    parts.push(subtree === null ? "subtree: not measured" : `${subtree.toLocaleString()} in subtree`);
  }
  return parts.join(" · ");
}

export function cardDetails(item: StudioItem, observed = false): string[] {
  switch (item.kind) {
    case "component": {
      const published = publicCount(item);
      const planned = Array.isArray(item.planned) ? item.planned.length : 0;
      return [
        ...(published === undefined ? [] : [`${published} ${observed ? "observed pub" : "public"}`]),
        ...(planned ? [`${planned} planned`] : []),
        ...componentCountDetails(item),
      ];
    }
    case "class": {
      const members = item.class_kind === "enum" ? item.enum_members : item.attributes?.map(field => field.name ?? "Name unpublished");
      if (!members?.length) return item.annotation == null ? [] : [item.annotation];
      const shown = members.slice(0, 2);
      if (members.length > shown.length) shown.push(`+${members.length - shown.length} published`);
      return shown;
    }
    case "directory":
    case "file_group":
    case "layer":
      return item.module_count == null ? [] : [`${item.module_count} ${item.module_count === 1 ? "module" : "modules"}`];
    case "method":
    case "function": {
      if (!item.signature_complete && item.parameters === undefined && item.returns == null) {
        return ["Signature not available"];
      }
      const parameters = item.parameters?.map(({ name, annotation }) =>
        annotation === null ? name : `${name}: ${annotation ?? "unknown"}`);
      return [`(${parameters?.join(", ") ?? "parameters unknown"}) → ${item.returns ?? "unknown"}${item.signature_complete ? "" : " · incomplete"}`];
    }
    default:
      return item.annotation == null ? [] : [item.annotation];
  }
}

export function isOperation(item: StudioItem) {
  return item.kind === "method" || item.kind === "function";
}

export function cardKind(item: StudioItem, observed: boolean) {
  if (item.module || item.class_kind) return `«${classifierLabel(item)}»`;
  if (item.kind === "file_group") return "Inventory range";
  if (item.kind !== "directory" && !(observed && item.kind === "component")) return `«${item.kind}»`;
  const published = item.languages?.length ? item.languages : item.language ? [item.language] : [];
  const part = observed && item.kind === "directory" && item.part;
  const names = part ? published.map(languageName) : published;
  const kind = part || (item.kind === "directory" ? "Directory" : "Package group");
  return `${kind} · ${item.language_unknown || !names.length ? [...names, "language unknown"].join(", ") : names.join(", ")}`;
}

export function itemName(item: StudioItem) {
  return item.display_name ?? item.name;
}

export function fileLabel(item: StudioItem) {
  return item.kind === "module" && item.path ? item.path.split("/").at(-1) || itemName(item) : itemName(item);
}

export function folderPath(item: StudioItem) {
  if (!item.path) return undefined;
  const slash = item.path.lastIndexOf("/");
  return slash < 0 ? "." : item.path.slice(0, slash);
}

const FILE_EXTENSIONS = new Set(["ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "rs", "dart"]);
const MAX_RELATIVE_LABEL = 24;

function moduleTokens(name: string): string[] {
  const parts = name.split(".");
  if (parts.length >= 2 && FILE_EXTENSIONS.has(parts[parts.length - 1])) {
    return [...parts.slice(0, -2), `${parts[parts.length - 2]}.${parts[parts.length - 1]}`];
  }
  return parts;
}

// Scope-relative module labels: strip the shared dot-prefix of the open scope (keeping file extensions
// intact) and use the shortest unique suffix when a relative name is still long or collides.
export function moduleLabels(items: readonly StudioItem[], shortest = false) {
  const modules = items.filter(item => item.kind === "module");
  const labels = new Map<string, string>();
  if (modules.length === 0) return labels;
  const tokenized = modules.map(item => ({ id: item.id, tokens: moduleTokens(itemName(item)) }));
  if (tokenized.length === 1) {
    const [{ id, tokens }] = tokenized;
    if (tokens.length > 1) labels.set(id, tokens[tokens.length - 1]);
    return labels;
  }
  const first = tokenized[0].tokens;
  let prefixLen = first.length;
  for (const { tokens } of tokenized.slice(1)) {
    let i = 0;
    while (i < prefixLen && i < tokens.length && first[i] === tokens[i]) i++;
    prefixLen = i;
    if (prefixLen === 0 && !shortest) return labels;
  }
  const entries = tokenized.map(({ id, tokens }) => {
    const rest = tokens.slice(prefixLen);
    const relative = rest.length > 0 ? rest : [tokens[tokens.length - 1]];
    return { id, tokens, relative, text: relative.join(".") };
  });
  const suffixLengths = new Map<string, number>();
  for (const entry of entries) {
    if (shortest || (entry.text.length > MAX_RELATIVE_LABEL && entry.relative.length > 1)) {
      suffixLengths.set(entry.id, 1);
    }
  }
  const textOf = (entry: typeof entries[number]) => {
    const len = suffixLengths.get(entry.id);
    return len === undefined ? entry.text : entry.tokens.slice(-len).join(".");
  };
  // Disambiguate any collisions by expanding the suffix length until every label in scope is unique.
  for (let step = 0; step < 16; step++) {
    const groups = new Map<string, typeof entries>();
    for (const entry of entries) {
      const label = textOf(entry);
      const list = groups.get(label) ?? [];
      list.push(entry);
      groups.set(label, list);
    }
    let collided = false;
    for (const group of groups.values()) {
      if (group.length < 2) continue;
      for (const entry of group) {
        const current = suffixLengths.get(entry.id) ?? entry.relative.length;
        if (current < entry.tokens.length) {
          suffixLengths.set(entry.id, current + 1);
          collided = true;
        }
      }
    }
    if (!collided) break;
  }
  for (const entry of entries) labels.set(entry.id, textOf(entry));
  return labels;
}
