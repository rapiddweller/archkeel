import type { StudioEdge } from "./studio-model.js";

export interface StorySite {
  path?: string | null;
  file?: string | null;
  line?: number | null;
  reference?: string | null;
}

export interface StoryExternal {
  system: string;
  label?: string;
  status: "observed_call" | "claim";
  binding?: "external" | "unknown";
  reason?: string;
  evidence: StorySite[];
  direction?: "reads" | "writes" | "reads_writes" | "touches" | "unknown";
  direction_evidence?: StorySite[];
  direction_reason?: string;
}

export interface StoryStep {
  node: string;
  status: string;
  chapter?: string | null;
  title?: string | null;
  lane?: string | null;
  function?: string;
  expression?: string | null;
  note?: string | null;
  question?: string | null;
  reason?: string | null;
  transition?: string;
  defined_at?: StorySite | null;
  evidence?: StorySite[];
  calls?: StudioEdge[];
  external?: StoryExternal[];
}

export interface StorySummary {
  id: string;
  title?: string;
}

export interface CheckedStory extends StorySummary {
  title: string;
  chapters: { id: string; title: string }[];
  coverage: { observed_only?: boolean };
  steps: StoryStep[];
}

// A call that the call-sequence reply publishes. No Studio view shows it; the client boundary still decodes it.
export interface CallStoryHop extends StudioEdge {
  source_owner?: string | null;
  target_owner?: string | null;
}
