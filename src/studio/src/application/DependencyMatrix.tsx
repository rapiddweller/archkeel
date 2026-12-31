import { CopyMcp } from "./CopyMcp.js";
import { useContext, useMemo, useState } from "react";
import type { AtlasData, AtlasModule } from "../api/studio-api.js";
import { groupRoutes, records, type Route, useAtlas } from "../atlas/Atlas.js";
import type { VerificationFinding } from "../model/verification-model.js";
import type { Workspace } from "../workspace/contracts.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { componentKeyOf } from "../workspace/workspace.js";
import {
  canInspectComponentStep,
  describeMatrixCell,
  hasDirectedPathStep,
  importCount,
  pairKey,
  pathsForPair,
  type MatrixAxis as Axis,
} from "./dependency-matrix-model.js";
import "./dependency-matrix.css";

export function FindingPath({
  finding,
  onStep,
  canStep,
}: {
  finding: VerificationFinding;
  onStep?: (from: string, to: string) => void;
  canStep?: (from: string, to: string) => boolean;
}) {
  if (!finding.path?.length) return null;
  return <ol className="finding-path" aria-label="Published dependency path">
    {finding.path.map((step, index) => <li key={index}>
      {onStep && (!canStep || canStep(step.from, step.to))
        ? <button type="button" onClick={() => onStep(step.from, step.to)}>
            <strong>{step.from} → {step.to}</strong>
          </button>
        : <strong>{step.from} → {step.to}</strong>}
      {step.possible && " · possible dependency"}
      {step.imports !== undefined && ` · ${importCount(step.imports)}`}
      {step.locations?.map((site, i) => <code key={i}> · {site.path}:{site.line}</code>)}
    </li>)}
  </ol>;
}

type MatrixProps = {
  inspectModule(id: string): React.ReactNode;
  workspace: Workspace;
  onInspect: Workspace["selectRelationship"];
  onInterfaces(provider: string): void;
};

export function DependencyMatrix(props: MatrixProps) {
  if (props.workspace.artifact === "target") return <p className="dependency-matrix" role="status">
    Target snapshots contain declarations only. Open a Verification snapshot to review measured imports.
  </p>;
  const snapshot = props.workspace.response?.snapshot;
  return snapshot ? <SnapshotMatrix key={snapshot} snapshot={snapshot} {...props} /> :
    <p role="status">No measured snapshot available.</p>;
}

function SnapshotMatrix({ snapshot, ...props }: MatrixProps & { snapshot: string }) {
  const data = useAtlas(snapshot, props.workspace.hideTests);
  if (typeof data !== "object") return <p className="dependency-matrix" role="status">
    {data ?? "Loading component imports…"}
  </p>;
  if (!data.components.length && !data.overview_imports?.length) return <p className="dependency-matrix" role="status">
    No component ownership or recorded local import pairs in this view.
  </p>;
  return <Matrix snapshot={snapshot} data={data} {...props} />;
}

const pageSize = 24;

function useAxis(components: readonly Axis[], axis: string) {
  const [offset, setOffset] = useState(0);
  const [query, setQuery] = useState("");
  const key = query.trim().toLowerCase();
  const matches = components.filter(item => [item.id, item.label, item.part].some(name => name?.toLowerCase().includes(key)));
  return {
    items: matches.slice(offset, offset + pageSize),
    controls: <div className="matrix-axis">
      <input type="search" aria-label={axis} placeholder={`Filter ${axis.toLowerCase()}`} value={query} onChange={event => {
        setQuery(event.currentTarget.value); setOffset(0);
      }} />
      <button type="button" disabled={!offset} aria-label={`Previous ${axis}`} onClick={() => setOffset(offset - pageSize)}>‹</button>
      <span>{matches.length ? `${offset + 1}–${Math.min(offset + pageSize, matches.length)} of ${matches.length}` : "No match"}</span>
      <button type="button" disabled={offset + pageSize >= matches.length}
        aria-label={`Next ${axis}`} onClick={() => setOffset(offset + pageSize)}>›</button>
    </div>,
  };
}

function Matrix({ snapshot, workspace, onInspect, onInterfaces, inspectModule, data }: MatrixProps & { snapshot: string; data: AtlasData }) {
  const observed = !data.components.length;
  const [pair, setPair] = useState<Preview>();
  function componentId(item: Axis) {
    return observed ? item.label : componentKeyOf({ id: item.id, name: item.label, kind: "component" });
  }
  const violations = useContext(ViolationContext);
  type Preview = { row: string; column: string; consumer: string | null; provider: string | null; label: string };
  const [focused, setFocused] = useState<Preview>();
  const [hovered, setHovered] = useState<Preview>();
  const hint = hovered ?? focused ?? pair;
  const { rows, nextCursor, loadMore, error, retry, head } = workspace.verification;
  const summary = workspace.verificationSummary;
  const bound = head?.snapshot === workspace.response?.snapshot && summary?.snapshot === head?.snapshot;
  const verified = data.total_violations !== null;
  const current = bound && summary?.kind === "current";
  // Keep the scale fixed when a filter or page hides the largest cross-component import.
  const { routes, grants, access, order, peak } = useMemo(() => {
    const access = new Map(data.access_without_import_count.map(a => [pairKey(a.source, a.target), a]));
    const grants = new Set(data.grants?.map(([from, to]) => pairKey(from, to)));
    let peak = 0;
    const routes = new Map<string, Route>();
    const volume = new Map<string, number>();
    for (const route of groupRoutes(data)) {
      routes.set(pairKey(route.source, route.target), route);
      if (route.source !== route.target) {
        peak = Math.max(peak, route.count);
        for (const id of [route.source, route.target]) volume.set(id, (volume.get(id) ?? 0) + route.count);
      }
    }
    const groups = new Map<string, Axis>();
    if (observed) for (const { overview, part } of data.modules) {
      if (overview && !groups.has(overview.id)) groups.set(overview.id, { ...overview, part });
    }
    const order = observed ? [...groups.values()] : [...data.components];
    order.sort((a, b) => (volume.get(b.id) ?? 0) - (volume.get(a.id) ?? 0));
    return { routes, grants, access, order, peak };
  }, [data, observed]);
  const consumers = useAxis(order, "Consumers");
  const providers = useAxis(order, "Providers");
  const declared = new Set(workspace.design.providers.map(provider => provider.item.id));
  const componentKeys = useMemo(() => {
    const keys = new Set<string>();
    if (!observed) for (const item of data.components) {
      const key = componentKeyOf({ id: item.id, name: item.label, kind: "component" });
      if (key) keys.add(key);
    }
    return keys;
  }, [data.components, observed]);
  const paths = bound ? rows.findings.filter(row => row.path?.length) : [];

  function cell(from: Axis, to: Axis) {
    const key = pairKey(from.id, to.id);
    const route = routes.get(key);
    const finding = current && violations.has(key);
    const grant = grants.has(key);
    const sites = route && "covered" in route ? route : access.get(key);
    const consumer = componentId(from);
    const provider = componentId(to);
    const inPublishedPath = !observed && current && hasDirectedPathStep(paths, consumer, provider);
    const info = describeMatrixCell({
      from, to, consumer, provider, route, grant, finding, sites, verified, peak, inPublishedPath,
      formatCount: observed ? records : importCount,
    });
    if (!info) return <td key={to.id} aria-label="No import count published" />;
    const preview = { row: from.id, column: to.id, consumer, provider, label: info.label };
    return <td key={to.id}>
      <button type="button" className="matrix-cell" data-internal={info.internal}
        data-in-path={info.inPublishedPath || undefined} aria-label={info.label} title={info.label}
        style={info.intensity ? { backgroundColor: `color-mix(in srgb, var(--matrix-high) ${info.intensity}, var(--matrix-low))` } : undefined}
        onFocus={() => setFocused(preview)} onBlur={() => setFocused(undefined)}
        onPointerEnter={() => setHovered(preview)} onPointerLeave={() => setHovered(undefined)}
        disabled={!consumer || !provider} onClick={() => observed ? setPair(preview) : consumer && provider && onInspect({ consumer, provider })}>
        {route?.count ?? "—"}
        {grant && <span className="matrix-flag grant">G</span>}
        {finding && <span className="matrix-flag">!</span>}
        {info.uncertain && <span className="matrix-flag pending">?</span>}
      </button>
    </td>;
  }
  const matchingPaths = !observed && current && hint ? pathsForPair(paths, hint.consumer, hint.provider) : [];

  return <section className="dependency-matrix" aria-label="Dependency matrix">
    <div className="matrix-tools">
      <h3>Dependency matrix</h3>
      {consumers.controls}{providers.controls}
      {!observed && <CopyMcp name="engineering_review" label="Copy ranked pairs" args={{snapshot: workspace.response?.snapshot, view: "dependencies", limit: 8}} />}
    </div>
    <div className="matrix-legend">
      <span className="matrix-scale">
        {peak ? <><span>{observed ? "Cross-group import records" : "Cross-component imports"}</span> 0 <i aria-hidden="true" /> {peak}</>
          : "No cross-group counts published"}
      </span>
      <span className="matrix-internal">Internal</span>
      {observed ? <span>Observed module groups · no component ownership</span> : <span>G · Declared grant</span>}
      {verified ? <span><span className="matrix-flag pending">?</span>Undecided access</span> : <span>Access decisions unavailable</span>}
      {current && <span><span className="matrix-flag">!</span>Linked finding</span>}
      {verified && !current && <span>Current finding overlay unavailable</span>}
      {data.partial_scope && <b>Partial scope</b>}
      {!observed && data.hidden_test_paths > 0 && <b>Component import totals include test paths.</b>}
      {data.capped_evidence && <b>Evidence capped</b>}
    </div>
    <div className="matrix-detail">{hint
      ? `${hint.label}${matchingPaths.length ? ` · ${matchingPaths.length} published path${matchingPaths.length === 1 ? "" : "s"}` : ""}`
      : (observed
        ? "Select a cell to inspect module pairs. One statement can produce many import records."
        : "Select a pair to inspect grants, access sites and evidence. A grant alone does not prove use. No call or import observed does not prove disuse.")}</div>
    {pair && <ModulePairs key={`${pair.row}\0${pair.column}`} data={data} {...pair} inspect={inspectModule} />}
    {consumers.items.length && providers.items.length ? <div className="matrix-grid">
      <table aria-label="Imports from row consumer to column provider">
        <thead><tr><th>Consumer ↓<br />Provider →</th>
          {providers.items.map(item => <th key={item.id} scope="col" title={componentId(item) ?? item.label}
            data-highlight={hint?.column === item.id}><span>{bound && declared.has(item.id)
              ? <button type="button" aria-label={`Inspect interfaces of ${componentId(item)}`}
                  onClick={() => onInterfaces(item.id)}>{componentId(item)}</button>
              : <bdi dir="ltr">{componentId(item)}</bdi>}</span></th>)}
        </tr></thead>
        <tbody>{consumers.items.map(from => <tr key={from.id}>
          <th scope="row" title={componentId(from) ?? from.label} data-highlight={hint?.row === from.id}>
            {componentId(from)}</th>
          {providers.items.map(to => cell(from, to))}
        </tr>)}</tbody>
      </table>
    </div> : <p>No components match the current axes.</p>}
    <div className="matrix-foot">
      <span>Ordered by {observed ? "cross-group" : "cross-component"} import volume. Blank cells have no published import count.</span>
      {current && <span>{rows.findings.length} of {summary.findingsCount} findings loaded</span>}
      {error ? <button type="button" onClick={retry}>Retry verification</button> :
        bound && nextCursor && <button type="button" onClick={loadMore}>Load more verification rows</button>}
    </div>
    {paths.length > 0 && <details>
      <summary>Published paths in loaded findings · {summary?.kind} snapshot</summary>
      {paths.map((row, i) => <section key={row.id ?? i}>
        {row.id ? <><code>{row.id}</code> · </> : null}<b>{row.rule}</b> · {row.cause}
        <FindingPath finding={row}
          onStep={observed ? undefined : (from, to) => onInspect({ consumer: from, provider: to, snapshot, finding: row })}
          canStep={observed ? undefined : (from, to) => canInspectComponentStep(componentKeys, from, to)} />
      </section>)}
    </details>}
  </section>;
}

function ModulePairs({ data, row, column, label, inspect }: {
  data: AtlasData; row: string; column: string; label: string; inspect: MatrixProps["inspectModule"];
}) {
  const [index, setIndex] = useState(0);
  const pairs = useMemo(() => {
    const files = new Map(data.modules.map(m => [m.id, m]));
    const matches: { from: AtlasModule; to: AtlasModule; count: number }[] = [];
    for (const route of data.module_imports ?? []) {
      const from = files.get(route.source), to = files.get(route.target);
      if (from?.overview?.id === row && to?.overview?.id === column) matches.push({ from, to, count: route.count });
    }
    return matches.sort((a, b) => b.count - a.count);
  }, [data, row, column]);
  const pair = pairs[index];
  if (!pair) return <p role="alert">Module endpoints unavailable.</p>;
  return <section aria-label="Module pairs">
    <b title={label}>Module pair {index + 1} of {pairs.length}</b> · <select aria-label="Module pair" value={index} onChange={e => setIndex(e.currentTarget.selectedIndex)}>
      {pairs.map(({from, to, count}, i) => <option key={i} value={i}>{count} · {from.path} → {to.path}</option>)}
    </select>
    <div>Consumer · {pair.from.path} {inspect(pair.from.id)}</div>
    <div>Provider · {pair.to.path} {inspect(pair.to.id)}</div>
  </section>;
}
