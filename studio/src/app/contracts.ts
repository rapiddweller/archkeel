import type { ArtifactKind, MapEdge, MapResponse, StudioItem } from "../studio-model.js";

// One facet selects published relation kinds. It never computes a relation.
export type FacetId = "structure" | "declared" | "imports" | "calls" | "interfaces" | "diff";

// The Workspace owns navigation state and the request order. It has no DOM and no layout.
export interface Workspace {
  artifact: ArtifactKind;
  /** Scope chain from the system down to the current scope. */
  scope: readonly StudioItem[];
  response: MapResponse | null;
  status: "loading" | "ready" | "error";
  error: string | null;
  facet: FacetId;
  selection: StudioItem | null;
  edge: MapEdge | null;
  open(item: StudioItem): void;
  up(index: number): void;
  setFacet(facet: FacetId): void;
  select(item: StudioItem | null): void;
  selectEdge(edge: MapEdge | null): void;
  retry(): void;
}

// The Whiteboard draws one published map page. It never fetches and never decides a verdict.
export interface WhiteboardProps {
  response: MapResponse;
  artifact: ArtifactKind;
  facet: FacetId;
  selectedId: string | null;
  onSelect(item: StudioItem | null): void;
  onOpen(item: StudioItem): void;
  onSelectEdge(edge: MapEdge): void;
}

// The Inspector explains one selection. It reads more evidence through the Architecture Client.
export interface InspectorProps {
  item: StudioItem | null;
  edge: MapEdge | null;
  artifact: ArtifactKind;
  response: MapResponse;
  onOpen(item: StudioItem): void;
  onSelect(item: StudioItem): void;
}
