import type { ArtifactKind, MapEdge, RelationKind, StudioItem } from "../model/studio-model.js";
import { fileLabel } from "./card-details.js";

export type ListSortField = "name" | "lines" | "incoming" | "outgoing" | "violations";
export type SortDirection = "asc" | "desc";
export type MetricAvailability = "measured" | "lower_bound" | "unavailable";
export type MetricClassification = "violation" | "indicator";

export interface ItemMetric {
  readonly value: number | null;
  readonly availability: MetricAvailability;
  readonly unit: string;
  readonly classification: MetricClassification;
  readonly level?: "normal" | "warning" | "high" | "critical" | "unknown";
  readonly note?: string;
}

export type ItemMetrics = Readonly<Record<Exclude<ListSortField, "name">, ItemMetric>>;

export interface ItemMetricsContext {
  readonly edges: readonly MapEdge[];
  readonly artifact: ArtifactKind;
  readonly observedOnly?: boolean;
  readonly scopeComplete?: boolean;
  readonly scopeTruncated?: boolean;
  readonly coverageComplete?: boolean | null;
  readonly coverageTruncated?: boolean | null;
  readonly verdict?: string | null;
  /** Published pairwise violation keys `${source}\0${target}` from ViolationContext. */
  readonly violatingPairs?: ReadonlySet<string>;
  /** Optional explicit per-item violation counts when published directly. */
  readonly violationCounts?: ReadonlyMap<string, { readonly count: number; readonly lowerBound?: boolean }>;
  /** Active relation kinds for incoming/outgoing counting; empty or omitted counts all edges in `edges`. */
  readonly activeKinds?: ReadonlySet<RelationKind>;
}

export interface FormattedMetricBadge {
  readonly text: string;
  readonly kindLabel: "Binding" | "Indicator";
  readonly unavailable: boolean;
  readonly lowerBound: boolean;
  readonly classification: MetricClassification;
  readonly level?: ItemMetric["level"];
  readonly title: string;
}

export const LIST_SORT_OPTIONS: readonly { readonly id: ListSortField; readonly label: string }[] = [
  { id: "name", label: "Name" },
  { id: "lines", label: "Direct size / lines" },
  { id: "incoming", label: "Incoming count" },
  { id: "outgoing", label: "Outgoing count" },
  { id: "violations", label: "Measured violations" },
];

const OBSERVED_KINDS: ReadonlySet<RelationKind> = new Set([
  "import", "import_site", "call", "source_call", "inferred_receiver",
]);

export function defaultSortDirection(field: ListSortField): SortDirection {
  return field === "name" ? "asc" : "desc";
}

function unavailableMetric(unit: string, classification: MetricClassification, note: string): ItemMetric {
  return { value: null, availability: "unavailable", unit, classification, note };
}

function isMissingNumber(value: number | null | undefined): value is null | undefined {
  return value === null || value === undefined || Number.isNaN(value);
}

/** Compare nullable numbers while sorting missing/unavailable values strictly last in either direction. */
export function compareNullableMetric(
  a: number | null | undefined,
  b: number | null | undefined,
  direction: SortDirection,
): number {
  const aMissing = isMissingNumber(a);
  const bMissing = isMissingNumber(b);
  if (aMissing && bMissing) return 0;
  if (aMissing) return 1;
  if (bMissing) return -1;
  return direction === "asc" ? a - b : b - a;
}

function lineMetric(item: StudioItem): ItemMetric {
  if (item.physical_lines) {
    const { count, level, lower_bound } = item.physical_lines;
    return {
      value: count,
      availability: lower_bound ? "lower_bound" : "measured",
      unit: count === 1 && !lower_bound ? "line" : "lines",
      classification: "indicator",
      level,
      note: lower_bound ? "Lower bound" : undefined,
    };
  }
  if (item.direct_module_count !== undefined && item.direct_module_count !== null) {
    const count = item.direct_module_count;
    return {
      value: count,
      availability: "measured",
      unit: count === 1 ? "direct file" : "direct files",
      classification: "indicator",
    };
  }
  return unavailableMetric("lines", "indicator", "Size not measured");
}

function buildViolationPairCounts(pairs?: ReadonlySet<string>): Map<string, number> {
  const counts = new Map<string, number>();
  if (!pairs || pairs.size === 0) return counts;
  for (const key of pairs) {
    const sep = key.indexOf("\u0000");
    if (sep < 0) continue;
    const source = key.slice(0, sep);
    const target = key.slice(sep + 1);
    counts.set(source, (counts.get(source) ?? 0) + 1);
    if (target !== source) {
      counts.set(target, (counts.get(target) ?? 0) + 1);
    }
  }
  return counts;
}

function violationMetric(
  item: StudioItem,
  ctx: ItemMetricsContext,
  pairCounts: ReadonlyMap<string, number>,
): ItemMetric {
  const direct = ctx.violationCounts?.get(item.id);
  if (direct) {
    const lower = direct.lowerBound === true;
    return {
      value: direct.count,
      availability: lower ? "lower_bound" : "measured",
      unit: direct.count === 1 && !lower ? "violation" : "violations",
      classification: "violation",
      note: lower ? "Lower bound" : undefined,
    };
  }
  if (ctx.artifact !== "verification" || ctx.observedOnly === true) {
    return unavailableMetric("violations", "violation", "No verification");
  }
  const pairCount = pairCounts.get(item.id) ?? 0;
  if (pairCount > 0) {
    return {
      value: pairCount,
      availability: "lower_bound",
      unit: pairCount === 1 ? "violating pair" : "violating pairs",
      classification: "violation",
      note: "Lower bound (pair findings)",
    };
  }
  if (ctx.verdict === "PASS") {
    return {
      value: 0,
      availability: "measured",
      unit: "violations",
      classification: "violation",
    };
  }
  return unavailableMetric("violations", "violation", "Not published per item");
}

export function extractItemMetrics(
  items: readonly StudioItem[],
  ctx: ItemMetricsContext,
): Map<string, ItemMetrics> {
  const activeKinds = ctx.activeKinds && ctx.activeKinds.size > 0 ? ctx.activeKinds : null;
  const observedKindsOnly = activeKinds !== null && [...activeKinds].every(kind => OBSERVED_KINDS.has(kind));
  const scanMissing = ctx.artifact === "target" && observedKindsOnly;
  const filteredEdges = activeKinds ? ctx.edges.filter(edge => activeKinds.has(edge.kind)) : ctx.edges;
  const incomingCounts = new Map<string, number>();
  const outgoingCounts = new Map<string, number>();
  const outgoingUnresolved = new Set<string>();
  // Internal observed_static `import` and `import_site` records can describe the same directed link.
  // Combine overlapping pairs with max instead of summing both counts.
  const localImports = new Map<string, { source: string; target: string; importWeight: number; siteWeight: number }>();
  for (const edge of filteredEdges) {
    const weight = edge.count ?? 1;
    if (edge.target !== null && edge.source !== edge.target) {
      if (
        edge.origin === "observed_static" && edge.scope_class === "internal" &&
        (edge.kind === "import" || edge.kind === "import_site")
      ) {
        const key = `${edge.source}\u0000${edge.target}`;
        const entry = localImports.get(key) ?? { source: edge.source, target: edge.target, importWeight: 0, siteWeight: 0 };
        if (edge.kind === "import") entry.importWeight += weight;
        else entry.siteWeight += weight;
        localImports.set(key, entry);
      } else {
        incomingCounts.set(edge.target, (incomingCounts.get(edge.target) ?? 0) + weight);
        outgoingCounts.set(edge.source, (outgoingCounts.get(edge.source) ?? 0) + weight);
      }
    } else if (edge.target === null) {
      outgoingCounts.set(edge.source, (outgoingCounts.get(edge.source) ?? 0) + weight);
      outgoingUnresolved.add(edge.source);
    }
  }
  for (const { source, target, importWeight, siteWeight } of localImports.values()) {
    const weight = Math.max(importWeight, siteWeight);
    incomingCounts.set(target, (incomingCounts.get(target) ?? 0) + weight);
    outgoingCounts.set(source, (outgoingCounts.get(source) ?? 0) + weight);
  }
  const partialScope = ctx.scopeComplete === false || ctx.scopeTruncated === true ||
    ctx.coverageTruncated === true || ctx.coverageComplete !== true;
  const edgeEvidencePresent = !scanMissing && (filteredEdges.length > 0 || ctx.coverageComplete === true);
  const allowsImportTargets = !activeKinds || activeKinds.has("import") || activeKinds.has("import_site");
  const pairCounts = buildViolationPairCounts(ctx.violatingPairs);

  const result = new Map<string, ItemMetrics>();
  for (const item of items) {
    const incoming = scanMissing
      ? unavailableMetric("incoming", "indicator", "No source scan")
      : item.kind === "file_group" && !incomingCounts.has(item.id)
        ? unavailableMetric("incoming", "indicator", "Inventory range")
        : !edgeEvidencePresent
          ? unavailableMetric("incoming", "indicator", "Relationships not measured")
          : {
            value: incomingCounts.get(item.id) ?? 0,
            availability: partialScope ? "lower_bound" as const : "measured" as const,
            unit: "in",
            classification: "indicator" as const,
            note: partialScope ? "Lower bound (incomplete scope)" : undefined,
          };

    let outgoing: ItemMetric;
    if (scanMissing) {
      outgoing = unavailableMetric("outgoing", "indicator", "No source scan");
    } else if (item.kind === "file_group" && !outgoingCounts.has(item.id)) {
      outgoing = unavailableMetric("outgoing", "indicator", "Inventory range");
    } else if (edgeEvidencePresent) {
      const lower = partialScope || outgoingUnresolved.has(item.id);
      outgoing = {
        value: outgoingCounts.get(item.id) ?? 0,
        availability: lower ? "lower_bound" : "measured",
        unit: "out",
        classification: "indicator",
        note: partialScope ? "Lower bound (incomplete scope)"
          : outgoingUnresolved.has(item.id) ? "Includes unresolved targets" : undefined,
      };
    } else if (item.import_targets && allowsImportTargets) {
      const { count, level, lower_bound } = item.import_targets;
      outgoing = {
        value: count,
        availability: lower_bound ? "lower_bound" : "measured",
        unit: count === 1 && !lower_bound ? "import target" : "import targets",
        classification: "indicator",
        level,
        note: lower_bound ? "Lower bound" : undefined,
      };
    } else {
      outgoing = unavailableMetric("outgoing", "indicator", "Relationships not measured");
    }

    result.set(item.id, {
      lines: lineMetric(item),
      incoming,
      outgoing,
      violations: violationMetric(item, ctx, pairCounts),
    });
  }
  return result;
}

export function sortInventoryItems(
  items: readonly StudioItem[],
  field: ListSortField,
  direction: SortDirection,
  metrics: ReadonlyMap<string, ItemMetrics>,
): StudioItem[] {
  const copy = [...items];
  copy.sort((a, b) => {
    if (field !== "name") {
      const valueA = metrics.get(a.id)?.[field]?.value;
      const valueB = metrics.get(b.id)?.[field]?.value;
      const cmp = compareNullableMetric(valueA, valueB, direction);
      if (cmp !== 0) return cmp;
    }
    const nameCmp = fileLabel(a).localeCompare(fileLabel(b));
    if (nameCmp !== 0) return field === "name" && direction === "desc" ? -nameCmp : nameCmp;
    return a.id.localeCompare(b.id);
  });
  return copy;
}

export function formatMetricBadge(metric: ItemMetric): FormattedMetricBadge {
  const kindLabel = metric.classification === "violation" ? "Binding" : "Indicator";
  if (metric.value === null || metric.availability === "unavailable") {
    const reason = metric.note ? ` (${metric.note})` : "";
    return {
      text: metric.classification === "violation" ? "Binding: Unavailable" : "Unknown",
      kindLabel,
      unavailable: true,
      lowerBound: false,
      classification: metric.classification,
      level: metric.level,
      title: `${kindLabel} measurement unavailable${reason}`,
    };
  }
  const lower = metric.availability === "lower_bound";
  const prefix = lower ? "≥" : "";
  const formatted = `${prefix}${metric.value.toLocaleString()} ${metric.unit}`;
  if (metric.classification === "violation") {
    const suffix = lower ? " · lower bound" : "";
    return {
      text: `Binding: ${formatted}${suffix}`,
      kindLabel,
      unavailable: false,
      lowerBound: lower,
      classification: "violation",
      title: metric.note ? `Binding rule violations: ${formatted} (${metric.note})` : `Binding rule violations: ${formatted}`,
    };
  }
  const levelTag = metric.level && metric.level !== "normal" && metric.level !== "unknown"
    ? ` · ${metric.level}` : "";
  const boundTag = lower ? " · lower bound" : "";
  return {
    text: `${formatted}${levelTag}${boundTag}`,
    kindLabel,
    unavailable: false,
    lowerBound: lower,
    classification: "indicator",
    level: metric.level,
    title: `Architectural indicator (non-binding): ${formatted}${levelTag}${metric.note ? ` · ${metric.note}` : ""}`,
  };
}
