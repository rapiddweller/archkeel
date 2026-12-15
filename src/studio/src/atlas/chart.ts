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

export interface Group {
  id: string;
  component: boolean;
  label: string;
  part: string | null;
  files: AtlasModule[];
  interfaces?: AtlasMetric;
  inbound: AtlasData["currents"];
  outbound: AtlasData["currents"];
  // Imports between modules of one component are neither inbound nor outbound.
  internal: AtlasData["currents"];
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
  const components = new Map<string, Group>();
  const parts = new Map<string | null, Group>();
  function group(id: string, label: string, part: string | null, component: boolean): Group {
    return { id, label, part, component, files: [], inbound: [], outbound: [], internal: [], volume: 0 };
  }
  for (const c of data.components) {
    components.set(c.id, { ...group(c.id, c.label, c.part, true), interfaces: c.declared_interfaces });
  }
  for (const file of data.modules) {
    let item = components.get(file.parent) ?? parts.get(file.part);
    if (!item) {
      item = group(file.part === null ? "unassigned" : `part:${file.part}`,
        file.part ? `Part · ${file.part}` : "Part unavailable", file.part, false);
      parts.set(file.part, item);
    }
    item.files.push(file);
  }
  for (const route of data.currents) {
    const source = components.get(route.source);
    const target = components.get(route.target);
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
  const groups = new Map(components);
  for (const part of parts.values()) groups.set(part.id, part);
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
