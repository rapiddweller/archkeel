import { useEffect, useRef, useState } from "react";
import { fetchEngineeringReview, type HotspotView, type HotspotPage } from "../api/studio-api.js";
import { Source } from "../inspector/index.js";
import { CopyMcp, sourceAction } from "./CopyMcp.js";
import "./hotspots.css";

interface Props {
  hideTests: boolean;
  snapshot: string;
  observedOnly: boolean;
  surface: React.ReactNode;
  onRule(rule: string): void;
  onPair(consumer: string, provider: string): void;
  inspectModule(id: string): React.ReactNode;
  onAtlas(): void;
}

const limit = 8;
const views: readonly HotspotView[] = ["findings", "coupling", "surface", "dependencies"];
const measures = {
  findings: { name: "Findings", title: "Findings by file", unit: "findings", rows: "files",
    hint: "Each file counts a finding once. A finding can span several files." },
  coupling: { name: "Coupling", title: "Import targets by module", unit: "targets", rows: "modules",
    hint: "Each target counts once per module. A high count calls for review." },
  surface: { name: "API surface", title: "Declared interfaces", unit: "interfaces", rows: "components",
    hint: "Check who uses these interfaces before narrowing the public API." },
  dependencies: { name: "Dependencies", title: "Imports between components", unit: "imports", rows: "pairs",
    hint: "Read each pair from consumer to provider. Import counts and access decisions use different units." },
};

export function Hotspots(props: Props) {
  const [view, setView] = useState<HotspotView>(props.observedOnly ? "coupling" : "findings");
  return <section className="review-hotspots" aria-label="Engineering hotspots">
    <nav aria-label="Hotspot measures">
      {views.map(v => <button key={v} type="button" data-hotspot-view={v} aria-pressed={v === view}
        onClick={() => setView(v)}>{measures[v].name}</button>)}
    </nav>
    {props.observedOnly && view === "findings"
      ? <p className="hotspot-message">Discovery has no rule findings. Choose Coupling or open a verified snapshot.</p>
      : <Ranking key={props.snapshot + view} {...props} view={view} onCoupling={() => setView("coupling")} />}
  </section>;
}

// Keep the first page's bar scale and row offsets even when a byte limit cuts pages short.
type Position = { cursor?: string; start: number; maximum?: number };

function Ranking(props: Props & { view: HotspotView; onCoupling(): void }) {
  const { snapshot, view, hideTests } = props;
  const [history, setHistory] = useState<Position[]>([{ start: 0 }]);
  const position = history[history.length - 1];
  const [page, setPage] = useState<Awaited<ReturnType<typeof fetchEngineeringReview>> | string>();
  const [index, setIndex] = useState(0);
  const evidence = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let current = true;
    fetchEngineeringReview(snapshot, view, position.cursor, limit, hideTests).then(
      result => { if (current) setPage(result); },
      reason => { if (current) setPage(reason instanceof Error ? reason.message : "Cannot load hotspots."); },
    );
    return () => { current = false; };
  }, [snapshot, view, position, hideTests]);

  function navigate(next: Position[]) {
    setIndex(0);
    setPage(undefined);
    setHistory(next);
  }
  const previous = <button type="button" aria-label="Previous page" disabled={history.length < 2}
    onClick={() => navigate(history.slice(0, -1))}>← Previous</button>;

  if (page === undefined) return <p className="hotspot-message" role="status">Loading hotspots…</p>;
  if (typeof page === "string") return <div className="hotspot-message" role="alert">
    {page} <button type="button" onClick={() => navigate([...history.slice(0, -1), { ...position }])}>Retry</button>
    {history.length > 1 && previous}
  </div>;

  if ("reason" in page) return <section className="hotspot-message">
    <p role="status">{measures[view].title} unavailable: {page.reason}.</p>
    {view === "surface" && props.surface}
    {(view === "surface" || view === "dependencies") && <div className="hotspot-actions">
      <button type="button" onClick={props.onCoupling}>Inspect module coupling</button>
      <CopyMcp name="engineering_review" args={{ view: "coupling", snapshot, limit, hide_tests: hideTests || undefined }} label="Copy coupling call" />
    </div>}
  </section>;

  const measure = measures[view];
  const { items, total, next_cursor: next, truncated, partial_scope, capped_evidence } = page;
  const maximum = position.maximum ?? items[0]?.count;
  const end = position.start + items.length;
  const selected = items[index];
  return <>
    <div className="hotspot-heading">
      <div><h2>{measure.title}</h2><p>{measure.hint}</p></div>
      <div className="hotspot-handoff"><CopyMcp name="engineering_review" args={{ view, snapshot, limit, hide_tests: hideTests || undefined, cursor: position.cursor }} />
        <details><summary>Connect an agent</summary>
          Start archkeel-mcp with the Root and Snapshot paths printed by Studio.
          <code>archkeel-mcp --root &quot;…&quot; --snapshot &quot;….sqlite3&quot;</code>
          A separate scan has a different ID.
        </details>
      </div>
    </div>
    <div className="hotspot-scope" role="status">
      {partial_scope && <strong>Partial scope</strong>}
      {capped_evidence && <strong>Evidence capped</strong>}
      {page.freshness !== "fresh" && <strong>Freshness · {page.freshness}</strong>}
      {!page.verified && <span>Observations only</span>}
      {page.view === "findings" && <span>Snapshot checks · {Object.entries(page.check_status_counts)
        .map(([status, count]) => `${status} ${count}`).join(" · ") || "No status reported"}</span>}
      {page.unlocated != null && page.unlocated > 0 && <span>Unlocated findings · {page.unlocated}</span>}
      {page.unavailable != null && page.unavailable > 0 && <span>Missing measurements · {page.unavailable}</span>}
      {(truncated || end < total) && !next && <strong>Partial result · no continuation available</strong>}
    </div>
    <div className="hotspot-content">
      <section className="hotspot-ranking" aria-label={measure.title}>
        <div className="hotspot-columns"><span>{measure.rows}</span><span>{measure.unit}</span></div>
        <div className="hotspot-list">
          {items.map((item, i) => <button type="button" key={i} aria-pressed={index === i}
            onClick={() => {
              setIndex(i);
              if (matchMedia("(max-width: 800px)").matches) evidence.current?.focus();
            }}>
            <span className="hotspot-rank" aria-hidden="true">{String(position.start + i + 1).padStart(2, "0")}</span>
            <span className="hotspot-name" title={"path" in item ? item.path : nameOf(item)}>
              <b>{nameOf(item)}</b>
              {"path" in item && item.path.includes("/") && <small>{item.path.slice(0, item.path.lastIndexOf("/"))}</small>}
            </span>
            <span className="hotspot-track" aria-hidden="true">
              {maximum > 0 && <span style={{ width: (item.count / maximum * 100) + "%",
                opacity: .55 + .45 * item.count / maximum }} />}
            </span>
            <strong>{"lower_bound" in item && item.lower_bound && "≥"}{item.count}</strong>
          </button>)}
          {!items.length && <p className="hotspot-message">No ranked rows available for this scope.</p>}
          {view === "surface" && !!page.unavailable && props.surface}
        </div>
        <div className="hotspot-pages">
          <span>{items.length ? `${position.start + 1}–${end} of ${total}` : `0 of ${total}`}</span>
          {previous}
          <button type="button" aria-label="Next page" disabled={!next}
            onClick={() => next && navigate([...history, { cursor: next, start: end, maximum }])}>Next →</button>
        </div>
      </section>
      {selected && <div className="hotspot-evidence" aria-label="Hotspot evidence" role="region" ref={evidence} tabIndex={-1}>
        <Evidence key={index} {...props} page={page} index={index} />
      </div>}
    </div>
  </>;
}

function nameOf(item: HotspotPage["items"][number]) {
  if ("path" in item) return item.path.slice(item.path.lastIndexOf("/") + 1);
  if ("consumer" in item) return `${item.consumer} → ${item.provider}`;
  return item.component;
}

function Evidence({ snapshot, page, index, onRule, onPair, inspectModule, onAtlas }: Props & {
  page: HotspotPage; index: number;
}) {
  if (page.view === "findings") {
    const item = page.items[index];
    const { line, module, source_reference: reference } = item;
    return <>
      <div className="hotspot-label">Example finding</div>
      <h3>{nameOf(item)}{line != null && <span> · line {line}</span>}</h3>
      <code>{item.path}</code>
      <div className="hotspot-rule"><b>{item.status && item.status + " · "}{item.rule}</b> {item.question_ids.join(" · ")}</div>
      {item.cause && <p><strong>{item.cause}</strong></p>}
      <p>Source · {item.source}{item.target && " → " + item.target}</p>
      {item.id && <code>{item.id}</code>}
      <div className="hotspot-actions">
        <button type="button" className="review-primary" onClick={() => onRule(item.rule)}>Review rule</button>
        {module && inspectModule(module)}
      </div>
      {reference ? <Source pageAction={sourceAction} snapshot={snapshot} reference={reference} path={item.path}
        line={line ?? undefined} autoOpen={!matchMedia("(max-width: 800px)").matches} />
        : <p>Source reference unavailable for this finding.</p>}
    </>;
  }
  const item = page.items[index];
  const minimum = "lower_bound" in item && item.lower_bound;
  return <>
    <div className="hotspot-label">Selected measurement</div>
    <h3>{nameOf(item)}</h3>
    {"path" in item && <><code>{item.path}</code><p>{item.module}</p></>}
    {"consumer" in item && <div className="hotspot-access">
      <span>Covered sites <b>{item.covered ?? "Unknown"}</b></span>
      <span>Undecided sites <b>{item.undecided ?? "Unknown"}</b></span>
    </div>}
    <p className="hotspot-value">
      <b>{minimum && "≥"}{item.count}</b> {measures[page.view].unit}
      {minimum && " · lower bound"}
      {"path" in item && item.component && " · " + item.component}
    </p>
    <div className="hotspot-actions">
      {"consumer" in item && <button type="button" className="review-primary"
        onClick={() => onPair(item.consumer, item.provider)}>Inspect pair</button>}
      {"module" in item && inspectModule(item.module)}
      <button type="button" onClick={onAtlas}>Open Atlas</button>
    </div>
  </>;
}
