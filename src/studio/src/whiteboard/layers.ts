import type { MapResponse } from "../model/studio-model.js";
import { publicCount } from "./card-details.js";

type LayerPage = Pick<MapResponse, "groups" | "items">;
type LayerCounts = { count: number; publicCount: number };
type Layers = ReadonlyMap<string, LayerCounts>;

const componentLimit = 40;

export function layerOverview({ groups, items }: LayerPage): Layers | null {
  const components = items.filter(item => item.kind === "component");
  if (components.length <= componentLimit) return null;
  const layers = new Map<string, LayerCounts>();
  for (const layer of groups) {
    if (layer.kind === "layer") layers.set(layer.id, { count: 0, publicCount: 0 });
  }
  for (const item of components) {
    const group = item.layer_group ?? item.parent;
    const layer = group ? layers.get(group) : undefined;
    if (group && layer) layers.set(group, { count: layer.count + 1, publicCount: layer.publicCount + (publicCount(item) ?? 0) });
  }
  return layers.size ? layers : null;
}

export function layerPage<T extends LayerPage>(page: T, layers: Layers): T {
  return { ...page, items: page.items.filter(item => {
    const group = item.layer_group ?? item.parent;
    return !group || !layers.has(group);
  }) };
}
