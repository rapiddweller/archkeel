import type { CallerSite } from "../api/studio-api.js";

/** Incoming caller site narrowed to non-null source coordinates inside Inspector. */
export interface IncomingCallerSite extends CallerSite { path: string; line: number }

export function hasSiteLocation(site: CallerSite): site is IncomingCallerSite {
  return site.path !== null && site.line !== null;
}

interface Folder { path: string; sites: IncomingCallerSite[] }

// Collapse shared directories, but never mix files that happen to have the same name.
export function groupSites(sites: IncomingCallerSite[], prefix: string): { path: string; groups: Map<string, Folder> } {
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
