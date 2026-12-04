import { api } from "./studio-api.js";
import { element, get } from "./studio-dom.js";
import type { StudioOverview } from "./studio-model.js";
import { artifactNow, setArtifact } from "./studio-state.js";

// A snapshot without an artifact field comes from a release before Target; it is a Verification.
export async function loadArtifact() {
  const { artifact } = await api<StudioOverview>("overview", { limit: 1 });
  setArtifact(artifact ?? { kind: "verification" });
  for (const id of ["native-report", "rule-verdicts"]) get(id).hidden = !hasVerdicts();
  const banner = get("artifact-banner");
  const target = isTarget();
  get("story").hidden = target;
  banner.hidden = !target;
  if (!target) return;
  const digest = artifactNow().contract_revision?.replace(/^[a-z0-9]+:/, "").slice(0, 8);
  banner.replaceChildren(element("span", "Target architecture - "
    + (digest ? `contract revision ${digest} - ` : "") + "no source verification"));
}

// A Target has no source scan: it shows neither verdicts nor coverage. A Discovery has no verdicts.
export const isTarget = () => artifactNow().kind === "target";
export const hasVerdicts = () => artifactNow().kind === "verification";
