import { useEffect, useState } from "react";

export interface WorkspaceIdentity {
  scope: string;
  selection: string | null;
  revision: string | null;
}

export type WorkspaceRequest<T> =
  | { status: "loading" }
  | { status: "error"; error: unknown }
  | { status: "ready"; value: T };

export function useWorkspaceRequest<T>(
  identity: WorkspaceIdentity,
  load: (identity: WorkspaceIdentity) => Promise<T>,
): WorkspaceRequest<T> {
  const [request, setRequest] = useState<WorkspaceRequest<T>>({ status: "loading" });

  useEffect(() => {
    let active = true;
    const current = { ...identity };
    setRequest({ status: "loading" });
    void load(current).then(
      (value) => { if (active) setRequest({ status: "ready", value }); },
      (error: unknown) => { if (active) setRequest({ status: "error", error }); },
    );
    return () => { active = false; };
  }, [identity.scope, identity.selection, identity.revision, load]);

  return request;
}
