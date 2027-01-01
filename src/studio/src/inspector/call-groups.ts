import type { CallerSite } from "../api/studio-api.js";
import type { StudioEdge } from "../model/studio-model.js";

export const evidenceLabel = {
  direct: "Resolved",
  partial: "Partly resolved",
  snapshot: "Scan declaration",
  index: "Index declaration",
  candidate: "Candidate",
  unknown: "Unresolved",
};
export type Evidence = keyof typeof evidenceLabel;

export function incomingEvidence(site: CallerSite): Evidence {
  if (site.resolution === "partially_resolved") return "partial";
  if (site.resolution === "resolved" || site.resolution === "local") return "direct";
  return site.declaration_origin ?? (site.resolution === "source_candidate" ? "candidate" : "unknown");
}

export function outgoingEvidence(edge: StudioEdge): Evidence {
  if (edge.target && (edge.resolution === "resolved" || edge.resolution === "local")) return "direct";
  if (edge.resolution === "partially_resolved") return "partial";
  if (edge.declaration_target) return "snapshot";
  return edge.resolution === "source_candidate" || edge.resolution === "candidate" ? "candidate" : "unknown";
}

interface Folder { path: string; sites: CallerSite[] }

// Collapse shared directories, but never mix files that happen to have the same name.
export function groupSites(sites: CallerSite[], prefix: string): { path: string; groups: Map<string, Folder> } {
  const groups = new Map<string, Folder>();
  for (const site of sites) {
    const end = site.path.indexOf("/", prefix.length);
    const path = end < 0 ? site.path : site.path.slice(0, end + 1);
    const child = groups.get(path);
    if (child) child.sites.push(site);
    else groups.set(path, { path, sites: [site] });
  }
  const [only] = groups.keys();
  if (groups.size === 1 && only.endsWith("/") && only !== prefix) return groupSites(sites, only);
  return { path: prefix, groups };
}
