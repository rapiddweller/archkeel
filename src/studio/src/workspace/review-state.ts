import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { fetchReview, type ReviewQueryArgs } from "../api/studio-api.js";
import type { ContractNodeView } from "../design-model/contracts.js";
import type { ReviewResponse } from "../model/review-model.js";
import type { StudioItem } from "../model/studio-model.js";
import type { InterfaceAccessScope, NeighborFocus, RelationshipContext, ReviewState } from "./contracts.js";
import { componentKeyOf } from "./relationship-context.js";

function buildReviewArgs(input: {
  relationshipContext: RelationshipContext | null;
  selection: StudioItem | null;
  scope: readonly StudioItem[];
  neighborFocus: NeighborFocus;
  contracts?: ReadonlyMap<string, ContractNodeView>;
}): ReviewQueryArgs | null {
  const { relationshipContext, selection, scope, neighborFocus, contracts } = input;
  if (relationshipContext) {
    if (
      relationshipContext.sourceComponentId &&
      relationshipContext.targetComponentId &&
      relationshipContext.consumer &&
      relationshipContext.provider
    ) {
      return { consumer: relationshipContext.consumer, provider: relationshipContext.provider, limit: 50 };
    }
    if (relationshipContext.focus) return null;
    if (relationshipContext.sourceComponentId && relationshipContext.consumer) {
      return { component: relationshipContext.consumer, direction: "out", limit: 50 };
    }
    return null;
  }
  const activeItem =
    selection && (selection.kind === "component" || selection.kind === "part")
      ? selection
      : [...scope].reverse().find(item => item.kind === "component" || item.kind === "part") ?? null;
  if (!activeItem) return null;
  const key = componentKeyOf(activeItem, contracts);
  if (!key) return null;
  const direction = neighborFocus === "in" || neighborFocus === "out" ? neighborFocus : "both";
  return { component: key, direction, limit: 50 };
}

export function useReviewState(input: {
  active: boolean;
  interfaceProvider: string | null;
  interfaceAccess?: InterfaceAccessScope | null;
  snapshotId: string | null;
  artifactVersion: number;
  contractRevision: string | null;
  relationshipContext: RelationshipContext | null;
  selection: StudioItem | null;
  scope: readonly StudioItem[];
  neighborFocus: NeighborFocus;
  contracts?: ReadonlyMap<string, ContractNodeView>;
}): ReviewState {
  const {
    active, snapshotId, artifactVersion, contractRevision, relationshipContext, selection, scope, neighborFocus,
    contracts, interfaceAccess,
  } = input;
  const provider = input.interfaceProvider?.replace(/^component:/, "");
  const scopeArgs = useMemo<ReviewQueryArgs | null>(
    () => interfaceAccess ? {
      provider: interfaceAccess.provider, ...(interfaceAccess.consumer ? { consumer: interfaceAccess.consumer } : {}), limit: 50,
    } : provider ? { provider, limit: 50 } : buildReviewArgs({ relationshipContext, selection, scope, neighborFocus, contracts }),
    [interfaceAccess, provider, relationshipContext, selection, scope, neighborFocus, contracts],
  );
  const scopeKey = scopeArgs
    ? JSON.stringify([snapshotId ?? "", artifactVersion, contractRevision ?? "", scopeArgs])
    : null;
  const [importScope, setImportScope] = useState<string | null>(null);
  const importsOnly = scopeKey !== null && scopeKey === importScope;
  const baseArgs = useMemo(() => scopeArgs && { ...scopeArgs, imports_only: importsOnly }, [scopeArgs, importsOnly]);
  const queryKey = scopeKey && JSON.stringify([scopeKey, importsOnly]);
  const [reloadNonce, setReloadNonce] = useState(0);
  const [state, setState] = useState<{
    key: string | null;
    status: ReviewState["status"];
    data: ReviewResponse | null;
    error: string | null;
  }>({ key: null, status: "idle", data: null, error: null });
  const epochRef = useRef(0);

  useEffect(() => {
    const epoch = ++epochRef.current;
    if (!active || !baseArgs || !queryKey) {
      setState({ key: null, status: "idle", data: null, error: null });
      return;
    }
    setState(prev => ({
      key: queryKey,
      status: "loading",
      data: prev.key === queryKey ? prev.data : null,
      error: null,
    }));
    void fetchReview(baseArgs).then(
      reply => {
        if (epoch !== epochRef.current) return;
        setState({ key: queryKey, status: "ready", data: reply, error: null });
      },
      (error: unknown) => {
        if (epoch !== epochRef.current) return;
        setState({
          key: queryKey,
          status: "error",
          data: null,
          error: error instanceof Error ? error.message : "Could not load relationship review.",
        });
      },
    );
  }, [active, baseArgs, queryKey, reloadNonce]);

  const loadMore = useCallback(() => {
    const cursor = state.data?.next_cursor;
    if (!active || !baseArgs || !queryKey || !cursor || state.status === "loading") return;
    const epoch = ++epochRef.current;
    void fetchReview({ ...baseArgs, cursor }).then(
      reply => {
        if (epoch !== epochRef.current) return;
        setState(prev => {
          if (prev.key !== queryKey || !prev.data) return prev;
          if (reply.snapshot !== prev.data.snapshot || reply.evaluated_contract_revision !== prev.data.evaluated_contract_revision ||
              reply.imports_only !== prev.data.imports_only || reply.provider !== prev.data.provider || reply.consumer !== prev.data.consumer ||
              reply.component !== prev.data.component || reply.direction !== prev.data.direction) {
            return { key: queryKey, status: "error", data: null, error: "The review pages describe different scopes or snapshots." };
          }
          const seen = new Set(prev.data.observed_accesses.map(item => item.relation_id));
          const mergedAccesses = [
            ...prev.data.observed_accesses,
            ...reply.observed_accesses.filter(item => !seen.has(item.relation_id)),
          ];
          return {
            key: queryKey,
            status: "ready",
            error: null,
            data: {
              ...reply,
              observed_accesses: mergedAccesses,
            },
          };
        });
      },
      (error: unknown) => {
        if (epoch !== epochRef.current) return;
        setState(prev => ({
          ...prev,
          status: "error",
          error: error instanceof Error ? error.message : "Could not load more review sites.",
        }));
      },
    );
  }, [active, baseArgs, queryKey, state.data, state.status]);

  const retry = useCallback(() => {
    setReloadNonce(n => n + 1);
  }, []);

  const current = state.key === queryKey;
  return { status: current ? state.status : "idle", data: current ? state.data : null,
    error: current ? state.error : null, loadMore, retry,
    showImports: only => setImportScope(only ? scopeKey : null) };
}
