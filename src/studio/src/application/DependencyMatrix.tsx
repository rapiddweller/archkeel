import { CopyMcp } from "./CopyMcp.js";
import { useContext, useMemo, useState } from "react";
import type { AtlasComponent, AtlasData, AtlasModule } from "../api/studio-api.js";
import { groupRoutes, records, type Route, useAtlas } from "../atlas/Atlas.js";
import type { VerificationFinding } from "../model/verification-model.js";
import type { Workspace } from "../workspace/contracts.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { componentKeyOf } from "../workspace/workspace.js";
import "./dependency-matrix.css";

function importCount(count: number) {
  return `${count} import${count === 1 ? "" : "s"}`;
}

export function FindingPath({ finding }: { finding: VerificationFinding }) {
  if (!finding.path?.length) return null;
  return <ol className="finding-path" aria-label="Published dependency path">
    {finding.path.map((step, index) => <li key={index}>
      <strong>{step.from} → {step.to}</strong>
      {step.possible && " · possible dependency"}
      {step.imports !== undefined && ` · ${importCount(step.imports)}`}
      {step.locations?.map((site, i) => <code key={i}> · {site.path}:{site.line}</code>)}
    </li>)}
  </ol>;
}

type MatrixProps = {
  inspectModule(id: string): React.ReactNode;
  workspace: Workspace;
  onPair(consumer: string, provider: string): void;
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
  return <Matrix data={data} {...props} />;
}

const pageSize = 24;
type Axis = Pick<AtlasComponent, "id" | "label" | "part" | "declared_interfaces">;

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

function Matrix({ workspace, onPair, onInterfaces, inspectModule, data }: MatrixProps & { data: AtlasData }) {
  const observed = !data.components.length;
  const [pair, setPair] = useState<Preview>();
  function componentId(item: Axis) {
    return observed ? item.label : componentKeyOf({ id: item.id, name: item.label, kind: "component" });
  }
  const violations = useContext(ViolationContext);
  type Preview = { row: string; column: string; label: string };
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
    const access = new Map(data.access_without_import_count.map(a => [`${a.source}\0${a.target}`, a]));
    const grants = new Set(data.grants?.map(([from, to]) => `${from}\0${to}`));
    let peak = 0;
    const routes = new Map<string, Route>();
    const volume = new Map<string, number>();
    for (const route of groupRoutes(data)) {
      routes.set(`${route.source}\0${route.target}`, route);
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
  const paths = bound ? rows.findings.filter(row => row.path?.length) : [];

  function cell(from: Axis, to: Axis) {
    const key = `${from.id}\0${to.id}`;
    const route = routes.get(key);
    const finding = current && violations.has(key);
    const grant = grants.has(key);
    const sites = route && "covered" in route ? route : access.get(key);
    if (!route && !finding && !grant && !sites) return <td key={to.id} aria-label="No import count published" />;
    const consumer = componentId(from);
    const provider = componentId(to);
    const internal = from.id === to.id;
    const uncertain = verified && !!sites?.undecided;
    const interfaces = to.declared_interfaces;
    const label = [
      `${consumer} → ${provider}`, route ? (observed ? records : importCount)(route.count) : "Import count unavailable",
      internal && "internal", grant && "declared grant", finding && "reported violation",
      verified && sites && `Access sites · ${sites.covered} covered · ${sites.undecided} undecided`,
      interfaces && `Provider interfaces declared: ${interfaces.lower_bound ? "≥" : ""}${interfaces.count}`,
    ].filter(Boolean).join(" · ");
    const preview = { row: from.id, column: to.id, label };
    const intensity = !internal && route ? `${100 * route.count / peak}%` : undefined;
    return <td key={to.id}>
      <button type="button" className="matrix-cell" data-internal={internal} aria-label={label} title={label}
        style={intensity ? { backgroundColor: `color-mix(in srgb, var(--matrix-high) ${intensity}, var(--matrix-low))` } : undefined}
        onFocus={() => setFocused(preview)} onBlur={() => setFocused(undefined)}
        onPointerEnter={() => setHovered(preview)} onPointerLeave={() => setHovered(undefined)}
        disabled={!consumer || !provider} onClick={() => observed ? setPair(preview) : consumer && provider && onPair(consumer, provider)}>
        {route?.count ?? "—"}
        {grant && <span className="matrix-flag grant">G</span>}
        {finding && <span className="matrix-flag">!</span>}
        {uncertain && <span className="matrix-flag pending">?</span>}
      </button>
    </td>;
  }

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
    <div className="matrix-detail">{hint?.label ?? (observed ? "Select a cell to inspect module pairs. One statement can produce many import records." : "Select a pair to inspect grants, access sites and evidence. A grant alone does not prove use.")}</div>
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
      {paths.map((row, i) => <section key={row.id ?? i}><b>{row.rule}</b> · {row.cause}<FindingPath finding={row} /></section>)}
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
