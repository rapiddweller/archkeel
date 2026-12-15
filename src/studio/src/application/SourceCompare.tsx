import { sourceAction } from "./CopyMcp.js";
import { useCallback, useEffect, useState } from "react";
import { fetchMapPage, fetchSearch } from "../api/studio-api.js";
import { Relations, Source } from "../inspector/index.js";
import type { ArtifactKind, MapResponse, StudioItem } from "../model/studio-model.js";
import { mapScope } from "../workspace/workspace-state.js";
import { Search } from "./Search.js";
import "./source-compare.css";

interface Scope {
  snapshot: string;
  artifact: ArtifactKind;
}

export function SourceCompare({ snapshot, artifact, moduleId }: Scope & { moduleId?: string }) {
  return <section className="source-compare" aria-label="Compare source">
    <p>Search each side for a symbol or module from this snapshot. Compare the decisions and their callers.
      Similar code alone does not establish a shared responsibility.</p>
    <div className="compare-panes">
      {["A", "B"].map(side => <SourcePane key={snapshot + side} moduleId={side === "A" ? moduleId : undefined} side={side} snapshot={snapshot} artifact={artifact} />)}
    </div>
  </section>;
}

export function SourcePane({ side, snapshot, artifact, onSelect, moduleId }: Scope & {
  side: string; moduleId?: string;
  onSelect?(item: StudioItem): void;
}) {
  const [item, setItem] = useState<StudioItem | null>(null);
  const select = useCallback((next: StudioItem) => { setItem(next); onSelect?.(next); }, [onSelect]);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!moduleId || item) return;
    let active = true;
    void fetchSearch({ id: moduleId, limit: 1 }, snapshot).then(page => {
      if (!active) return;
      if (page.items[0]?.id === moduleId) select(page.items[0]);
      else setFailed(true);
    }, () => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [item, moduleId, snapshot, select]);
  return <section className="source-compare-pane" aria-label={"Source " + side}>
    <header>
      <b>{side}</b>
      <strong title={item?.name}>{item?.display_name ?? item?.name ?? "Select a definition"}</strong>
      <Search id={"compare-" + side} snapshot={snapshot} onSelect={select} />
    </header>
    {!item && moduleId && <p role="status">{failed ? "Module unavailable. Choose a definition." : "Opening module…"}</p>}
    {item && <Definition key={item.id} snapshot={snapshot} artifact={artifact} item={item} select={select} />}
  </section>;
}

function Definition({ snapshot, artifact, item, select }: Scope & { item: StudioItem; select(item: StudioItem): void }) {
  const [context, setContext] = useState<MapResponse | null>();
  const [caller, setCaller] = useState<string>();
  const [error, setError] = useState(false);
  const [site, setSite] = useState(0);
  const sites = item.declaration_evidence;
  const location = sites?.[site];
  const reference = location?.reference ?? item.source;

  // The map publishes the owner chain on every page. We need no graph expansion.
  useEffect(() => {
    let active = true;
    void fetchMapPage(item.id, mapScope(item), null, 1).then(
      page => { if (active) setContext(page.snapshot === snapshot && page.scope_chain.at(-1)?.id === item.id ? page : null); },
      () => { if (active) setContext(null); },
    );
    return () => { active = false; };
  }, [item, snapshot]);

  useEffect(() => {
    if (!caller || caller === item.id) return;
    let active = true;
    void fetchSearch({ id: caller, limit: 1 }, snapshot).then(page => {
      if (!active) return;
      setCaller(undefined);
      const result = page.items[0];
      if (result?.id === caller) select(result);
      else setError(true);
    }, () => { if (active) { setCaller(undefined); setError(true); } });
    return () => { active = false; };
  }, [caller, item.id, select, snapshot]);

  const owner = context?.scope_chain.slice().reverse().find(node => node.kind === "component");
  const coverage = context?.coverage;
  return <>
    <p className="compare-owner">
      {item.language && <span>{item.language} · </span>}{item.kind} · {artifact === "discovery" ? "Group" : "Owner"}{" "}
      <strong>{context === undefined ? "loading…" : owner?.display_name ?? owner?.name ?? "unknown"}</strong>
      {item.part && " · " + item.part}
    </p>
    <div className="compare-calls">
      {error && <p role="alert">Caller details unavailable for this snapshot.</p>}
      <Relations item={item} kind="call" direction="in" title="Recorded callers"
        snapshot={snapshot} artifact={artifact} parts={coverage?.parts}
        complete={coverage?.complete === true && !coverage.truncated && !coverage.call_coverage_partial}
        onOpenRelated={id => { setError(false); setCaller(id); }} />
    </div>
    {sites && sites.length > 1 && <label>Declaration <select value={site} onChange={event => setSite(Number(event.currentTarget.value))}>
      {sites.map((entry, index) => <option key={entry.evidence_id} value={index}>{entry.path}:{entry.line}</option>)}
    </select></label>}
    <Source pageAction={sourceAction} autoOpen snapshot={snapshot} reference={reference} language={item.language} />
  </>;
}
