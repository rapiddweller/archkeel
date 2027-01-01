import type { CallerSite } from "../api/studio-api.js";
import type { StudioEdge } from "../model/studio-model.js";

/** One vocabulary for incoming and outgoing call evidence in Explorer. */
export const evidenceLabel = {
  direct: "Resolved",
  partial: "Partially resolved",
  snapshot: "Scan declaration",
  index: "Index declaration",
  candidate: "Candidate",
  unknown: "Unresolved",
} as const;
export type Evidence = keyof typeof evidenceLabel;

export function incomingEvidence(site: CallerSite): Evidence {
  if (site.resolution === "partially_resolved") return "partial";
  if (site.resolution === "resolved" || site.resolution === "local") return "direct";
  if (site.declaration_origin) return site.declaration_origin;
  return site.resolution === "source_candidate" || site.resolution === "candidate" ? "candidate" : "unknown";
}

export function outgoingEvidence(edge: StudioEdge): Evidence {
  if (edge.target !== null && (edge.resolution === "resolved" || edge.resolution === "local")) return "direct";
  if (edge.resolution === "partially_resolved") return "partial";
  if (edge.declaration_target) return "snapshot";
  return edge.resolution === "source_candidate" || edge.resolution === "candidate" ? "candidate" : "unknown";
}

export function outgoingSiteEvidence(site: CallerSite): Evidence {
  if (site.callee != null && (site.resolution === "resolved" || site.resolution === "local")) return "direct";
  if (site.resolution === "partially_resolved") return "partial";
  if (site.declaration_origin) return site.declaration_origin;
  return site.resolution === "source_candidate" || site.resolution === "candidate" ? "candidate" : "unknown";
}
