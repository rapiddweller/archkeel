import type { KeyboardEvent } from "react";
import type { AtlasData, AtlasMetric, AtlasModule } from "../api/studio-api.js";

export const layers = ["Windows", "Gaps", "Coupling", "API surface"] as const;
export type Layer = typeof layers[number] | null;
export function metricText(value?: AtlasMetric) {
  return value ? `${value.lower_bound ? "≥" : ""}${value.count}` : "Unavailable";
}

const reviewColors = {
  normal: "var(--atlas-module)", warning: "var(--unknown)", high: "var(--accent)",
  critical: "var(--accent)", unknown: "var(--line-strong)",
};

export type Route = AtlasData["currents"][number] | NonNullable<AtlasData["overview_imports"]>[number];

export function groupRoutes(data: AtlasData): Route[] {
  return data.components.length ? data.currents : data.overview_imports ?? [];
}

export interface Group {
  id: string;
  component: boolean;
  label: string;
  part: string | null;
  files: AtlasModule[];
  interfaces?: AtlasMetric;
  inbound: Route[];
  outbound: Route[];
  internal: Route[];
  volume: number;
}

export function towerScale(modules: AtlasModule[]) {
  const targets = !modules.some(file => file.physical_lines !== null);
  const value = (file: AtlasModule) => targets ? file.import_targets?.count : file.physical_lines;
  const peak = modules.reduce((max, file) => Math.max(max, value(file) ?? 0), 1);
  return {
    targets, value,
    height: (file: AtlasModule) => {
      const ratio = (value(file) ?? 0) / peak;
      return targets ? Math.sqrt(ratio) : ratio;
    },
    unit: targets ? "distinct import targets per file" : "physical lines",
    lowerBound: (file: AtlasModule) => targets && file.import_targets?.lower_bound,
  };
}
export type TowerScale = ReturnType<typeof towerScale>;

export function groupsFor(data: AtlasData, scale = towerScale(data.modules)) {
  const groups = new Map<string, Group>();
  function group(id: string, label: string, part: string | null, component: boolean): Group {
    return { id, label, part, component, files: [], inbound: [], outbound: [], internal: [], volume: 0 };
  }
  for (const c of data.components) {
    groups.set(c.id, { ...group(c.id, c.label, c.part, true), interfaces: c.declared_interfaces });
  }
  for (const file of data.modules) {
    let item = groups.get(file.parent);
    if (!item?.component) {
      const { id, label } = file.overview ?? (file.part
        ? { id: `part:${file.part}`, label: `Part · ${file.part}` }
        : { id: file.id, label: file.path });
      item = groups.get(id) ?? group(id, label, file.part, false);
      groups.set(id, item);
    }
    item.files.push(file);
  }
  for (const route of groupRoutes(data)) {
    const source = groups.get(route.source);
    const target = groups.get(route.target);
    if (!source || !target) throw new Error("Missing Atlas endpoint");
    source.volume += route.count;
    if (source === target) {
      source.internal.push(route);
      continue;
    }
    source.outbound.push(route);
    target.inbound.push(route);
    target.volume += route.count;
  }
  for (const item of groups.values()) {
    item.files.sort((a, b) => (scale.value(b) ?? -1) - (scale.value(a) ?? -1));
    item.inbound.sort((a, b) => b.count - a.count);
    item.outbound.sort((a, b) => b.count - a.count);
  }
  return groups;
}

export function mark(file: AtlasModule, layer: Layer, group: Group, measured = "var(--atlas-module)") {
  if (layer === "Coupling") return reviewColors[file.import_targets?.level ?? "unknown"];
  if (layer === "API surface") return reviewColors[group.interfaces?.level ?? "unknown"];
  if (layer === "Windows" && file.window_violations) return "var(--fail)";
  if (layer === "Gaps" && file.gap_count) return "var(--unknown)";
  if (file.physical_lines === null) return "var(--line-strong)";
  return file.physical_lines > 500 ? "var(--accent)" : measured;
}

export function pick(label: string, select: () => void) {
  return {
    role: "button", tabIndex: 0, "aria-label": label, onClick: select,
    onKeyDown(event: KeyboardEvent) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        select();
      }
    },
  };
}
