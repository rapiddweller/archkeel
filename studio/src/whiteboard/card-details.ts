import type { StudioItem } from "../model/studio-model.js";

export function publicCount(item: StudioItem) {
  return item.public_names?.length ?? item.public?.length;
}

export function cardDetails(item: StudioItem): string[] {
  switch (item.kind) {
    case "component": {
      const published = publicCount(item);
      const planned = Array.isArray(item.planned) ? item.planned.length : 0;
      return [
        ...(published === undefined ? [] : [`${published} public`]),
        ...(planned ? [`${planned} planned`] : []),
        ...(item.module_count === null ? ["not measured"]
          : item.module_count === undefined ? []
          : [`${item.module_count} ${item.module_count === 1 ? "module" : "modules"}`]),
      ];
    }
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
  if (item.kind !== "directory" && !(observed && item.kind === "component")) return `«${item.kind}»`;
  const languages = item.languages?.length ? item.languages : item.language ? [item.language] : [];
  const known = !item.language_unknown && languages.length > 0;
  return `Package group · ${known ? languages.join(", ") : [...languages, "language unknown"].join(", ")}`;
}

export function itemName(item: StudioItem) {
  return item.display_name ?? item.name;
}

export function moduleLabels(items: readonly StudioItem[]) {
  const modules = items.filter(item => item.kind === "module");
  const names = modules.map(itemName);
  const root = names.reduce((shortest, name) => !shortest || name.length < shortest.length ? name : shortest, "");
  const labels = new Map<string, string>();
  if (!root || names.length <= 1 || names.some(name => name !== root && !name.startsWith(`${root}.`))) {
    return labels;
  }
  for (const item of modules) {
    const name = itemName(item);
    labels.set(item.id, name === root ? root.split(".").at(-1) ?? root : name.slice(root.length + 1));
  }
  return labels;
}
