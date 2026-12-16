import type { KeyboardEvent } from "react";
import type { AtlasData, AtlasMetric, AtlasModule } from "../api/studio-api.js";

export const layers = ["Windows", "Gaps", "Coupling", "API surface"] as const;
export type Layer = typeof layers[number] | null;
export function metricText(value?: AtlasMetric) {
  return value ? `${value.lower_bound ? "≥" : ""}${value.count}` : "Unavailable";
}

const reviewColors = {
  normal: "var(--atlas-module)", warning: "var(--unknown)", high: "var(--accent)",
  critical: "var(--fail)", unknown: "var(--line-strong)",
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

type Link = { file: AtlasModule; count: number };
export type Flow = { file: AtlasModule; incoming: Link[]; outgoing: Link[] };

export const metrics = ["Physical lines", "Import targets", "Local consumers", "Local dependencies",
  "Calls", "Typing positions", "Untyped private accesses"] as const;
export type Height = typeof metrics[number];

export function measurement(metric: Height, nodes?: ReadonlyMap<string, Flow>) {
  return (file: AtlasModule) => {
    switch (metric) {
      case "Physical lines": return file.physical_lines;
      case "Import targets": return file.import_targets?.count;
      case "Local consumers": return nodes?.get(file.id)?.incoming.length;
      case "Local dependencies": return nodes?.get(file.id)?.outgoing.length;
      case "Calls": return file.calls_total;
      case "Typing positions": return file.typing_positions;
      case "Untyped private accesses": return file.untyped_private_accesses;
    }
  };
}

export function towerScale(data: AtlasData, metric: Height, limit?: number, nodes?: ReadonlyMap<string, Flow>) {
  const targets = metric === "Import targets";
  const scaled = metric !== "Physical lines";
  const value = measurement(metric, nodes);
  const peak = data.modules.reduce((max, file) => Math.max(max, value(file) ?? 0), 1);
  const threshold = limit ?? (scaled ? Math.max(1, Math.ceil(Math.sqrt(peak))) : data.line_limit);
  const lowerBound = (file: AtlasModule) => targets && file.import_targets?.lower_bound;
  let over = 0, uncertain = 0;
  for (const file of data.modules) {
    const n = value(file);
    if (n != null && n > threshold) over++;
    else if (n == null || lowerBound(file)) uncertain++;
  }
  const bands = [
    { max: Math.floor(threshold * .3), color: "#478aa7" },
    { max: Math.floor(threshold * .6), color: "#29b89e" },
    { max: threshold, color: "#e5bf45" },
    { max: threshold * 2, color: "#ff6949" },
    { max: Infinity, color: "#cb3075" },
  ].filter((band, i, all) => !i || band.max > all[i - 1].max);
  return {
    targets, scaled, value, metric, threshold, bands, over, uncertain, lowerBound,
    color(file: AtlasModule) {
      const n = value(file);
      return n == null ? undefined : bands.find(b => n <= b.max)?.color;
    },
    height: (file: AtlasModule) => {
      const ratio = (value(file) ?? 0) / threshold;
      return ratio <= 1 ? .6 * Math.sqrt(ratio) : 1 - .4 / ratio;
    },
    unit: targets ? "distinct import targets per file" : metric === "Physical lines" ? "physical lines" :
      metric === "Local consumers" ? "other local modules importing this file" :
      metric === "Local dependencies" ? "other local modules this file imports" : metric.toLowerCase(),
  };
}
export type TowerScale = ReturnType<typeof towerScale>;

export function groupsFor(data: AtlasData, scale: TowerScale) {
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

export function mark(file: AtlasModule, layer: Layer, group: Group, scale: TowerScale) {
  if (layer === "Coupling") return reviewColors[file.import_targets?.level ?? "unknown"];
  if (layer === "API surface") return reviewColors[group.interfaces?.level ?? "unknown"];
  if (layer === "Windows" && file.window_violations) return "var(--fail)";
  if (layer === "Gaps" && file.gap_count) return "var(--unknown)";
  return scale.color(file) ?? "none";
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
