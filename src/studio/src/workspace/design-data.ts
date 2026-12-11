import { useEffect, useMemo, useState } from "react";
import { contractsFromSnapshot, forEachPublished, matchesEvaluatedContract, treeFromContract, validContractDocuments, type ArchitectureTree } from "./architecture-tree.js";
import { fetchContractNode } from "../api/contract-overview.js";
import type { DesignData, StudioMode } from "./contracts.js";
import type { ContractDocumentSnapshot, ContractNodeView, UmlView } from "../design-model/contracts.js";
import { fetchRelations } from "../api/studio-api.js";
import type { ArtifactKind, MapResponse, StudioEdge, StudioItem } from "../model/studio-model.js";
import {
  contractExport, interfacesForScope, projectSystemContainerDependencies, relationsFromContracts, scopeFromPublished,
  withDeclaredGrantConstants, type PublishedScope,
} from "../design-interface/design-scope.js";

type Contracts = ReadonlyMap<string, ContractNodeView>;
const noContracts: Contracts = new Map();
const noComponents: readonly StudioItem[] = [];

// The Workspace owns these requests: the contract nodes and the `requires` relations of the Design scope.
// In Verification mode, Design reads live v6 contract documents directly so switching modes or reloading never triggers a source scan.
export function useDesignData(input: {
  artifact: ArtifactKind;
  mode: StudioMode; response: MapResponse | null; scope: readonly StudioItem[];
  tree: ArchitectureTree | null; treeError: string | null; view: UmlView; revision: string | undefined;
  contractSnapshot?: ContractDocumentSnapshot | null;
}): DesignData {
  const { artifact, mode, response, scope, tree, treeError, view, revision, contractSnapshot = null } = input;
  const owner = scope.at(-1) ?? tree?.root;
  const snapshot = response?.snapshot;
  const [fetchedContracts, setFetchedContracts] = useState<Contracts | null>(null);
  const [contractError, setContractError] = useState<string | null>(null);
  const [result, setResult] = useState<{
    response: MapResponse; view: UmlView; projection: PublishedScope;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [request, setRequest] = useState(0);
  const components = useMemo(() => tree
    ? [...tree.items.values()].filter(item => item.kind === "component") : noComponents, [tree]);

  const liveContracts = useMemo(
    () => contractSnapshot ? contractsFromSnapshot(contractSnapshot) : null,
    [contractSnapshot],
  );
  const contracts = liveContracts ?? fetchedContracts;
  const liveOnly = artifact === "verification";

  useEffect(() => {
    if (mode !== "design" || liveOnly || liveContracts !== null || !snapshot || !tree) return;
    let active = true;
    const records = new Map<string, ContractNodeView>();
    void forEachPublished(components, () => active, async item => {
      records.set(item.id, await fetchContractNode(item.id, snapshot, revision));
    }).then(
      () => { if (active) setFetchedContracts(records); },
      (error: unknown) => {
        if (active) setContractError(error instanceof Error ? error.message : "The contract node request failed.");
        active = false;
      },
    );
    return () => { active = false; };
  }, [mode, liveOnly, liveContracts, snapshot, tree, components, revision, request]);

  useEffect(() => {
    if (mode !== "design" || liveOnly || !response || !owner || !tree) return;
    const members = view === "interface" ? [owner]
      : response.items.filter(item => item.kind === "component" && item.parent === owner.id);
    const subjects = [owner, ...members.filter(item => item.id !== owner.id)].filter(item => item.kind === "component");
    const pages = new Map<string, StudioEdge[]>();
    let active = true;
    setError(null);
    void forEachPublished(subjects, () => active, async item => {
      pages.set(item.id, await readRequires(item.id, () => active));
    }).then(
      () => {
        if (!active) return;
        const relations = subjects.flatMap(item => pages.get(item.id) ?? []);
        setResult({ response, view, projection: scopeFromPublished(view, owner, members, tree.items, relations, noContracts) });
      },
      (error: unknown) => {
        if (active) setError(error instanceof Error ? error.message : "The design scope request failed.");
        active = false;
      },
    );
    return () => { active = false; };
  }, [mode, liveOnly, response, owner, tree, view, request]);

  const liveProjection = useMemo<PublishedScope | null>(() => {
    if (mode !== "design" || !liveOnly || !liveContracts || !tree || !owner) return null;
    const resolvedOwner = owner.id === "system" ? tree.root : (tree.items.get(owner.id) ?? tree.root);
    const members = view === "interface"
      ? [resolvedOwner]
      : [...(tree.children.get(resolvedOwner.id) ?? [])].filter(item => item.kind === "component");
    const subjects = [resolvedOwner, ...members.filter(item => item.id !== resolvedOwner.id)]
      .filter(item => item.kind === "component");
    const relations = relationsFromContracts(subjects, tree.items, liveContracts);
    return scopeFromPublished(view, resolvedOwner, members, tree.items, relations, liveContracts);
  }, [mode, liveOnly, liveContracts, tree, owner, view]);

  const projection = liveOnly ? liveProjection : result?.projection;
  // Contract nodes name the components in the declared UML, so interfaces and cross-container projections wait for them.
  const published = useMemo(() => {
    if (!projection) return null;
    if (!contracts) return projection.scope;
    const baseDeps = liveOnly ? projection.scope.dependencies : withDeclaredGrantConstants(projection.scope.dependencies, contracts);
    const crossDeps = projection.scope.view === "system" && tree && !liveOnly
      ? projectSystemContainerDependencies(
        projection.scope.owner, projection.scope.members, tree.items, contracts, baseDeps,
      )
      : [];
    const scope = {
      ...projection.scope,
      dependencies: [...baseDeps, ...crossDeps],
      contracts,
      holds: liveOnly ? [] : (result?.response.declared_hold ?? []),
    };
    return { ...scope, interfaces: interfacesForScope(scope) };
  }, [projection, result, contracts, tree, liveOnly]);
  const exported = useMemo(() => contracts ? contractExport(contracts, components) : null, [contracts, components]);
  return {
    scope: published,
    dropped: projection?.dropped ?? 0,
    loading: mode === "design" && !error && !treeError && (
      liveOnly
        ? liveProjection === null
        : (!result || result.response !== response || result.view !== view)
    ),
    error, contractError,
    exported,
    exportRefusal: mode !== "design" || contractError || contracts !== null
      ? "The artifact does not publish a complete contract tree."
      : "Loading published contract nodes.",
    retry() {
      setError(null);
      setContractError(null);
      setRequest(count => count + 1);
    },
  };
}

async function readRequires(element: string, active: () => boolean): Promise<StudioEdge[]> {
  const relations = new Map<string, StudioEdge>();
  let cursor: string | undefined;
  do {
    const page = await fetchRelations({ element, kind: "requires", limit: 100, cursor });
    if (!active()) return [];
    for (const edge of page.items) {
      if (relations.has(edge.id)) throw new Error("The relations pages repeat a dependency.");
      relations.set(edge.id, edge);
    }
    if (page.next_cursor === null && page.total != null && page.total !== relations.size) {
      throw new Error("The relations pages are missing dependencies.");
    }
    cursor = page.next_cursor ?? undefined;
  } while (cursor);
  return [...relations.values()];
}

// A snapshot can reuse live documents only when Core identified the complete evaluated revision.
export function useExploreInterfaceScope(input: {
  snapshot: ContractDocumentSnapshot | null; tree: ArchitectureTree | null; owner: StudioItem | undefined;
  live: string | null; evaluated: string | null; issues: readonly unknown[]; verified: boolean;
}) {
  const { snapshot, tree, owner, live, evaluated, issues, verified } = input;
  return useMemo(() => {
    if (!verified || !snapshot || !validContractDocuments(snapshot) || !matchesEvaluatedContract(live, evaluated, issues)) return null;
    const contractTree = treeFromContract(snapshot, tree);
    if (!contractTree) return null;
    const provider = owner?.id === "system" ? contractTree.root : contractTree.items.get(owner?.id ?? "");
    if (!provider || provider.kind !== "component") return null;
    const contracts = contractsFromSnapshot(snapshot);
    if (!contracts.get(provider.id)?.node) return null;
    const members = (contractTree.children.get(provider.id) ?? []).filter(item => item.kind === "component");
    const subjects = [provider, ...members];
    const relations = relationsFromContracts(subjects, contractTree.items, contracts);
    const base = scopeFromPublished(members.length ? "components" : "interface", provider, members, contractTree.items, relations, contracts).scope;
    return { ...base, interfaces: interfacesForScope(base) };
  }, [verified, snapshot, tree, owner, live, evaluated, issues]);
}
