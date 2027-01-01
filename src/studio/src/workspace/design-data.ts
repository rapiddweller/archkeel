import { useEffect, useMemo, useState } from "react";
import { forEachPublished, isParentLoaded } from "./architecture-tree.js";
import { contractsFromSnapshot, matchesEvaluatedContract, validContractDocuments } from "./contract-tree.js";
import { fetchContractNode } from "../api/contract-overview.js";
import type { ArchitectureTree, DesignData, ScopeDepth, StudioMode, VerificationSummary } from "./contracts.js";
import { scopeMembersForDepth } from "./scope-depth.js";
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
  mode: StudioMode; depth?: ScopeDepth; response: MapResponse | null; scope: readonly StudioItem[];
  tree: ArchitectureTree | null; treeError: string | null; view: UmlView; revision: string | undefined;
  contractSnapshot: ContractDocumentSnapshot | null;
  exploreOwner?: string;
  verificationSummary: VerificationSummary | null;
  contractFailed: boolean;
  contractIssues: readonly unknown[];
  interfaceProvider: string | null;
}): DesignData {
  const { artifact, mode, depth = "direct", response, scope, tree, treeError, revision, contractSnapshot,
    exploreOwner, verificationSummary, contractIssues, interfaceProvider, contractFailed } = input;
  const evaluated = verificationSummary?.contractRevision;
  const changed = verificationSummary?.contractChanged;
  const view = mode === "design" ? input.view : "interface";
  const owner = scope.at(-1) ?? tree?.root;
  const snapshot = response?.snapshot;
  const [fetchedContracts, setFetchedContracts] = useState<Contracts | null>(null);
  const [contractError, setContractError] = useState<string | null>(null);
  const [result, setResult] = useState<{
    response: MapResponse; view: UmlView; depth: ScopeDepth; projection: PublishedScope;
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
      : depth === "descendants" ? scopeMembersForDepth(tree, owner.id, depth)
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
        setResult({ response, view, depth, projection: scopeFromPublished(view, owner, members, tree.items, relations, noContracts) });
      },
      (error: unknown) => {
        if (active) setError(error instanceof Error ? error.message : "The design scope request failed.");
        active = false;
      },
    );
    return () => { active = false; };
  }, [mode, depth, liveOnly, response, owner, tree, view, request]);

  // Only a matching evaluated revision can supply declarations in Explore.
  const ownerId = exploreOwner ?? [...scope].reverse().find(item => item.kind === "component" || item.kind === "system")?.id;
  const { providers, interfaceNotice } = useMemo(() => {
    const unavailable = { providers: [], interfaceNotice: "Evaluated interfaces are unavailable." };
    const empty = { providers: [], interfaceNotice: "No declared interfaces in this scope." };
    if (mode !== "explore" || !liveOnly || contractFailed || treeError) return unavailable;
    if (!contractSnapshot || !contracts || !tree || evaluated === undefined) return { providers: [], interfaceNotice: "Loading evaluated interfaces…" };
    const live = contractSnapshot.architectureRevision;
    if (changed || (evaluated && live && live !== evaluated)) {
      return { providers: [], interfaceNotice: "Contract changed. Rescan to view evaluated interfaces." };
    }
    if (!ownerId || !matchesEvaluatedContract(live, evaluated, contractIssues) || !validContractDocuments(contractSnapshot)) return unavailable;
    const root = ownerId === "system" ? tree.root : tree.items.get(ownerId);
    if (!root) return unavailable;
    if (!isParentLoaded(tree, root.id)) {
      return tree.failedParents?.has(root.id) ? unavailable : { providers: [], interfaceNotice: "Loading evaluated interfaces…" };
    }
    const members = tree.children.get(root.id) ?? [];
    const declarations = interfacesForScope({ owner: root, members, context: [], view: "components", contracts });
    if (!("items" in declarations)) return declarations.state === "empty" ? empty : unavailable;
    const byProvider = new Map<string, string[]>();
    for (const { providerId, name, proposal } of declarations.items) {
      if (!providerId) continue;
      const names = byProvider.get(providerId) ?? [];
      names.push(proposal ? name + " (planned)" : name);
      byProvider.set(providerId, names);
    }
    const providers = [root, ...members].flatMap(item => {
      const names = byProvider.get(item.id);
      return names ? [{ item, names }] : [];
    });
    return providers.length ? { providers, interfaceNotice: null } : unavailable;
  }, [mode, liveOnly, tree, treeError, ownerId, contractSnapshot, evaluated, contractIssues, contracts, changed, contractFailed]);

  const selectedOwner = mode === "design" ? owner : providers.find(({ item }) => item.id === interfaceProvider)?.item;
  // Explore and Design name one owner with different records. Only the record of this tree is an input.
  const resolved = selectedOwner && (selectedOwner.id === "system" ? tree?.root : tree?.items.get(selectedOwner.id));
  const liveProjection = useMemo<PublishedScope | null>(() => {
    if (!liveOnly || !liveContracts || !tree || !resolved) return null;
    const members = view === "interface" ? [resolved]
      : scopeMembersForDepth(tree, resolved.id, depth);
    const subjects = [resolved, ...members.filter(item => item.id !== resolved.id)];
    const relations = relationsFromContracts(subjects, tree.items, liveContracts);
    return scopeFromPublished(view, resolved, members, tree.items, relations, liveContracts);
  }, [liveOnly, liveContracts, tree, resolved, view, depth]);

  const projection = liveOnly ? liveProjection : mode === "design" ? result?.projection : null;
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
  const exported = useMemo(() => mode === "design" && contracts ? contractExport(contracts, components) : null, [mode, contracts, components]);
  return {
    scope: published, providers, interfaceNotice,
    dropped: projection?.dropped ?? 0,
    loading: mode === "design" && !error && !treeError && (
      liveOnly
        ? liveProjection === null
        : (!result || result.response !== response || result.view !== view || result.depth !== depth)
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
