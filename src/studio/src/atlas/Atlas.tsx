import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { fetchAtlas, type AtlasData, type AtlasModule } from "../api/studio-api.js";
import { groupRoutes, groupsFor, layers, measurement, metrics, metricText, towerScale, type Flow, type Group, type Height, type Layer } from "./chart.js";
import { CodeFingerprint } from "./CodeFingerprint.js";
import { CodeSkyline } from "./CodeSkyline.js";
import { CodeStrata } from "./CodeStrata.js";
import { ImportCurrents, ModuleCurrents, moduleFlows, records } from "./ImportCurrents.js";
import "./atlas.css";

const modes = ["Currents", "Skyline", "Fingerprint", "Strata"] as const;
type Mode = typeof modes[number];
const titles = {
  Currents: "Import Currents", Skyline: "Code Skyline", Fingerprint: "Code Fingerprint", Strata: "Architectural Strata",
};
const count = (n: number | null, noun: string) => `${n} ${noun}${n === 1 ? "" : "s"}`;
// A repository path breaks after a slash, not inside a file name.
const pathText = (path: string) => path.split("/").map((part, index, parts) =>
  <Fragment key={index}>{part}{index < parts.length - 1 && <>/<wbr /></>}</Fragment>);

export function useAtlas(snapshot: string, hideTests = false) {
  const [result, setResult] = useState<AtlasData | string>();
  useEffect(() => {
    let active = true;
    setResult(undefined);
    fetchAtlas(snapshot, hideTests).then(data => {
      if (active) setResult(data);
    }, () => {
      if (active) setResult("Cannot read this snapshot. Refresh Studio.");
    });
    return () => { active = false; };
  }, [snapshot, hideTests]);
  return result;
}

export interface AtlasView {
  mode?: Mode;
  selected?: string;
  center?: string;
  moduleFocus?: boolean;
  neighbors?: boolean;
  city?: boolean;
  height?: Height;
  layer?: Layer;
  limits?: Partial<Record<Height, number>>;
  hideTests?: boolean;
  connections?: boolean;
}

interface Navigation {
  view: AtlasView;
  change(view: AtlasView): void;
  selectedId?: string;
  explore(id: string): ReactNode;
}

export function Atlas({ snapshot, close, ...navigation }: Navigation & { snapshot: string; close(): void }) {
  const { view } = navigation;
  const result = useAtlas(snapshot, view.hideTests);
  function change(next: AtlasView) {
    if (view.mode !== next.mode || view.selected !== next.selected || view.center !== next.center ||
        view.moduleFocus !== next.moduleFocus || view.neighbors !== next.neighbors ||
        view.city !== next.city || view.height !== next.height || view.layer !== next.layer ||
        view.hideTests !== next.hideTests || view.limits !== next.limits || view.connections !== next.connections) navigation.change(next);
  }
  const data = typeof result === "object" ? result : undefined;
  const hasRoutes = data && (groupRoutes(data).length || data.module_imports?.length);
  const mode = view.mode && (view.mode !== "Currents" || hasRoutes) ? view.mode : hasRoutes ? "Currents" : "Fingerprint";
  return <section className="atlas" aria-label="Atlas">
    <nav className="studio-seg" aria-label="Atlas views">
      <button onClick={close}>← Back to Explore</button>
      <strong>Atlas</strong>
      {data && modes.filter(name => name === "Currents" ? hasRoutes : data.modules.length)
        .map(name => <button key={name} aria-pressed={mode === name} onClick={() => {
          if (mode !== name) change({ ...view, mode: name });
        }}>{name}</button>)}
      {(view.hideTests || (data?.module_imports && data.total_violations === null)) &&
        <label title="Filter by test folders and file names. Inline tests can remain.">
          <input type="checkbox" checked={!!view.hideTests}
            onChange={e => change({ ...view, hideTests: e.target.checked })} /> Hide tests by path
          {view.hideTests && data && ` · ${data.hidden_test_paths} hidden`}
        </label>}
      <small title={snapshot}>Repository snapshot · {snapshot.slice(0, 8)}</small>
    </nav>
    {data && view.hideTests && !data.modules.length ? <p role="status">No modules match. Clear Hide tests by path.</p> :
      data ? <Scene data={data} mode={mode} {...navigation} change={change} /> :
      <p role="status">{typeof result === "string" ? result : "Loading snapshot…"}</p>}
  </section>;
}

function Scene({ data, mode, selectedId, explore, view, change }: Navigation & { data: AtlasData; mode: Mode }) {
  const flows = useMemo(() => data.module_imports ? moduleFlows(data) : undefined, [data]);
  const height = view.height ?? (data.modules.some(m => m.physical_lines !== null)
    ? "Physical lines" : "Import targets");
  const limit = view.limits?.[height];
  const scale = useMemo(() => towerScale(data, height, limit, flows?.nodes), [data, height, limit, flows]);
  const available = useMemo(() => new Set(metrics.filter(metric => {
    const value = measurement(metric, flows?.nodes);
    return data.modules.some(file => value(file) != null);
  })), [data, flows]);
  const groups = useMemo(() => groupsFor(data, scale), [data, scale]);
  const hubs = useMemo(() => [...groups.values()].filter(g => g.volume || !data.components.length)
    .sort((a, b) => b.volume - a.volume), [groups, data.components]);
  const owners = useMemo(() => [...groups.values()].filter(g => g.files.length)
    .sort((a, b) => b.files.length - a.files.length), [groups]);
  const verified = data.total_violations !== null;
  const unowned = owners.some(g => !g.component);
  const routes = groupRoutes(data);
  const moduleFocus = view.moduleFocus ?? !routes.length;
  const coupling = data.modules.some(m => m.import_targets);
  const surface = owners.some(g => g.interfaces);
  const center = view.center ? flows?.nodes.get(view.center) : undefined;
  const selection = useMemo(() => {
    const id = view.selected ?? selectedId;
    const current = id && (groups.get(id) ?? data.modules.find(m => m.id === id));
    if (current) return current;
    if (center) return center.file;
    if (flows) return hubs[0] ?? flows.connected[0]?.file;
    if (verified || routes.length) return;
    if (!coupling) return owners.find(g => g.interfaces);
    return data.modules.reduce((top, file) =>
      (file.import_targets?.count ?? -1) > (top.import_targets?.count ?? -1) ? file : top);
  }, [view.selected, selectedId, center, groups, data, flows, hubs, verified, routes.length, coupling, owners]);
  const layer = view.layer ?? null;
  const [labels, setLabels] = useState(true);
  const [isolate, setIsolate] = useState(false);
  const currents = mode === "Currents";
  const strata = mode === "Strata";
  const metricLabel = mode === "Fingerprint" ? "Color by" : "Height";
  const neighbors = view.neighbors ?? !!flows;
  const city = view.city ?? true;
  const district = mode === "Skyline" && city;
  const spatial = strata || district;
  const review = !currents && !spatial && (layer === "Coupling" || layer === "API surface");
  const [attention, setAttention] = useState(false);
  const [reset, setReset] = useState(0);
  const chosen = useMemo(() => selection && "parent" in selection
    ? owners.find(group => group.files.includes(selection)) : selection && groups.get(selection.id), [owners, selection, groups]);
  const choices = currents && hubs.length ? hubs : owners;
  const focus = chosen && choices.includes(chosen) ? chosen : choices[0];
  const targetHeights = (strata || mode === "Skyline") && scale.targets;
  const showTargets = targetHeights || (mode === "Fingerprint" && (layer === "Coupling" || scale.targets));
  const files = useMemo(() => showTargets && !scale.targets
    ? [...(focus?.files ?? [])].sort((a, b) => (b.import_targets?.count ?? -1) - (a.import_targets?.count ?? -1))
    : focus?.files ?? [], [showTargets, scale, focus]);
  const file = selection && "parent" in selection ? selection :
    (flows && focus?.files.find(flows.isConnected)) ?? files[0];
  const inspector = useRef<HTMLElement>(null);
  useEffect(() => { inspector.current?.scrollTo(0, 0); }, [mode, focus?.id]);
  useEffect(() => {
    inspector.current?.querySelector(".atlas-files [aria-pressed=true]")?.scrollIntoView({ block: "nearest" });
  }, [file, mode, height, layer, focus]);
  const action = file && explore(file.id);
  const node = file && flows?.nodes.get(file.id);
  const mutual = useMemo(() => {
    const sources = new Set(node?.incoming.map(link => link.file));
    return node?.outgoing.filter(link => sources.has(link.file)) ?? [];
  }, [node]);
  const neighborhood = strata && neighbors ? center ?? node : undefined;
  const connections = spatial && !neighborhood && (view.connections ?? strata) ? node : undefined;
  function select(next?: AtlasModule | Group) {
    change({ ...view, center: undefined, selected: next?.id });
  }
  function inspect(next: AtlasModule) {
    change({ ...view, center: neighborhood?.file.id, selected: next.id });
  }
  function focusImports(next: AtlasModule) {
    change({ ...view, center: undefined, selected: next.id, neighbors: true, mode: "Strata" });
  }
  const spatialLink = node && !strata && <button onClick={() => focusImports(node.file)}>Explore dependencies in 3D</button>;
  const toggle = currents && flows && routes.length > 0 && <nav className="studio-seg" aria-label="Currents view">
    <button aria-pressed={!moduleFocus} onClick={() => change({ ...view, moduleFocus: false })}>Wheel</button>
    <button aria-pressed={moduleFocus} onClick={() => change({ ...view, moduleFocus: true })}>Module focus</button>
  </nav>;
  if (currents && flows && moduleFocus) {
    return <>{toggle}<ModuleScene data={data} flows={flows} selected={file} select={select}>{action}{spatialLink}</ModuleScene></>;
  }
  const missing = data.modules.filter(m => m.physical_lines === null).length;
  const noRoutes = !routes.length && !data.module_imports?.length;
  const heightLegend = targetHeights && !coupling ? "Flat outlines · import target counts unavailable" :
    <>Tower height = {scale.unit} · 60% at limit, compressed above
      {targetHeights && <span>Dashed roof = ≥ lower bound · Hollow = unavailable · Solid flat = 0</span>}</>;
  const located = data.modules.reduce((n, m) => n + m.window_violations + m.gap_count, 0);
  const unlocated = (data.total_window_violations ?? 0) + (data.total_gaps ?? 0) - located;
  return <>
    {toggle}
    <div className="atlas-summary" role="status">
      {data.components.length > 0 && <span>{count(data.components.length, "component")}</span>}
      {data.modules.length > 0 && <span>{count(data.modules.length, "module")}</span>}
      {unowned && <span>{data.components.length ? "Includes unassigned modules" : "Module groups · no component owners"}</span>}
      {verified ? <>
        <span className={data.total_violations ? "atlas-fail" : ""}>{count(data.total_violations, "violation")} · {count(data.total_window_violations, "window")}</span>
        <span>{count(data.total_gaps, "gap")}</span>
      </> : <span>Verification totals unavailable</span>}
      {data.partial_scope && <strong>Partial scope · results may be missing</strong>}
      {data.capped_evidence && <strong>Evidence capped</strong>}
      {missing > 0 && <strong>{missing === data.modules.length ? "File sizes unavailable" : `${missing} unmeasured · no line count`}</strong>}
      {unlocated > 0 && <strong>{unlocated} windows or gaps without a unique module</strong>}
      {(noRoutes || !surface || !coupling) && <details>
        <summary>Missing measurements</summary>
        {noRoutes && <p>Currents needs recorded import routes.</p>}
        {!surface && <p>API surface needs declared interfaces.</p>}
        {!coupling && <p>Coupling needs import target counts.</p>}
        {!verified && <p>Windows and gaps need a verification report.</p>}
      </details>}
    </div>
    <div className="atlas-body">
      <section className="atlas-stage">
        {focus && <header className="studio-seg">
          <h2>{titles[mode]}</h2>
          {currents ? <>
            <button aria-pressed={!isolate} onClick={() => setIsolate(false)}>All routes</button>
            <button aria-pressed={isolate} onClick={() => setIsolate(true)}>Isolate</button>
          </> : strata ? <>
            {node && <>
              <button aria-pressed={!neighbors} onClick={() => change({ ...view, center: undefined, neighbors: false })}>All decks</button>
              <button aria-pressed={neighbors} onClick={() => change({ ...view, neighbors: true })}>Direct imports</button>
            </>}
            {verified && <button aria-pressed={attention} onClick={() => setAttention(!attention)}>Only what needs attention</button>}
            <button aria-pressed={labels} onClick={() => setLabels(!labels)}>Labels</button>
          </> : mode === "Skyline" && <>
            <button aria-pressed={!city} onClick={() => change({ ...view, city: false })}>Overview</button>
            <button aria-pressed={city} onClick={() => change({ ...view, city: true })}>3D district</button>
          </>}
          {spatial && !neighborhood && node &&
            <button aria-pressed={!!connections} onClick={() => change({ ...view, connections: !connections })}>Connections</button>}
          {!currents && <label>{metricLabel} <select aria-label={metricLabel} value={!spatial && layer ? layer : height} onChange={event => {
            const next = metrics.find(metric => metric === event.currentTarget.value);
            if (next) change({ ...view, height: next, layer: null });
          }}>
            {!spatial && layer && <option disabled>{layer}</option>}
            {metrics.map(metric => <option key={metric} disabled={!available.has(metric)}>{metric}</option>)}
          </select></label>}
          {!currents && (spatial || !layer) && <ColorLimit key={`${height}:${scale.threshold}`}
            threshold={scale.threshold} apply={value => change({ ...view, limits: { ...view.limits, [height]: value } })} />}
          {spatial ? <button onClick={() => setReset(reset + 1)}>Reset view</button> : !currents && <>
            {mode === "Fingerprint" && <button aria-pressed={labels} onClick={() => setLabels(!labels)}>Labels</button>}
            {layers.filter(name => name === "Coupling" ? coupling : name === "API surface" ? surface : verified)
              .map(name => <button key={name} aria-pressed={layer === name} onClick={() => change({ ...view, layer: layer === name ? null : name })}>{name}</button>)}
          </>}
        </header>}
        {!focus ? <p>No modules in this snapshot. Return to Explore and scan the source files.</p> :
          currents ? <ImportCurrents hubs={choices} routes={routes} focus={focus} isolate={isolate} select={select} /> :
          spatial ? <CodeStrata key={`${reset}:${district}:${!!neighborhood}`} data={data} owners={owners} focus={focus} scale={scale} selected={file} select={inspect}
            focusImports={flows ? focusImports : undefined}
            neighborhood={neighborhood} district={district} connections={connections}
            labels={labels} attention={strata && attention && verified} /> :
          mode === "Skyline" ? <CodeSkyline groups={owners} scale={scale} selected={file} layer={layer} select={select} /> :
          <CodeFingerprint groups={owners} focus={focus} labels={labels} layer={layer} select={select} selectedFile={file} scale={scale} />}
        {focus && <footer>{currents ? <>
          Size and width show import records · one statement can produce many records
          <span className="atlas-pass">● Inbound</span><span className="atlas-accent">● Outbound</span>
          <span>↻ Internal</span>
          {hubs.some(g => !g.volume) && <span>○ No recorded routes</span>}
        </> : spatial ? <>
          {heightLegend}
          {connections && <span>Visible links · teal: consumers · orange: dependencies · dashed: both</span>}
          {neighborhood ? <span>Teal: local consumers → center → orange: local dependencies</span> :
            district ? <span>One district · {focus.label}</span> : <>
              <span>{!data.components.length && "Decks show module groups · "}Deck order is for display</span>
              {!connections && routes.some(r => r.source !== r.target) && <span className="atlas-pass">┃ Cross-deck imports</span>}
            </>}
          <span>Outline: selected module</span>
          {verified && <><span className="atlas-fail">● Windows</span><span className="atlas-gap">● Gaps{data.currents.length > 0 && " · ┃ Undecided access"}</span></>}
          {height === "Physical lines" && missing > 0 && <span>○ Unmeasured</span>}
        </> : <>
          {mode === "Fingerprint" ? unowned ? "One dot per module · grouping does not imply ownership" : "One dot per module · grouped by owner" :
            heightLegend}
          {mode === "Fingerprint" && !layer ? <>
            <span>Color: {scale.unit} · hollow = unavailable · crosshair = selected</span>
          </> : review ? <>
            <span>Review hints · {layer === "Coupling" ? "distinct import targets per file" : "declared interfaces per owner"}</span>
            <span className="atlas-gap">● Warning</span>
            <span className="atlas-accent">● High</span><span className="atlas-fail">● Critical</span>
            {(!targetHeights || layer === "API surface") && <span>○ Unknown or unavailable · ≥ lower bound</span>}
          </> : <>
          {verified && <span className={layer === "Windows" ? "atlas-fail" : "atlas-gap"}>● {layer}</span>}
          {!targetHeights && missing > 0 && <span>○ Unmeasured</span>}
          </>}
        </>}
        {!currents && (spatial || !layer) && <div className="atlas-bands">
          {scale.bands.map(({ max, color }, i) => {
            const min = i ? scale.bands[i - 1].max + 1 : 0;
            return <span key={max}><i style={{ background: color }} />{min}{max === Infinity ? "+" : max === min ? "" : `–${max}`}</span>;
          })}
          <strong>{scale.over} confirmed over {scale.threshold}{scale.uncertain > 0 && ` · ${scale.uncertain} uncertain`}</strong>
        </div>}
        </footer>}
      </section>
      {focus && <aside ref={inspector} aria-label="Atlas inspector">
        <h3>Inspector</h3>
        <select aria-label={unowned && (!currents || !focus.component) ? "Module group" : "Component"} value={focus.id}
          onChange={event => select(groups.get(event.target.value))}>
          {choices.map(g => <option key={g.id} value={g.id}>{g.label} · {currents ? g.volume : g.files.length}</option>)}
        </select>
        {!focus.component && focus.part && <p>Part · {focus.part}</p>}
        {currents ? <>
          <h2>{focus.label}</h2>
          <p>{focus.volume ? records(focus.volume) : "No recorded routes"} {focus.volume > 0 && focus.volume === hubs[0].volume && <b className="atlas-accent">· Top volume</b>}</p>
          {(["inbound", "outbound"] as const).map(direction => {
            const routes = focus[direction];
            const inbound = direction === "inbound";
            return <section key={direction}>
              <h3>{inbound ? "Inbound" : "Outbound"} · {records(routes.reduce((n, r) => n + r.count, 0))}</h3>
              {verified && focus.component && routes.every((r): r is AtlasData["currents"][number] => "covered" in r) && <p>Access records<br />
                <span className="atlas-pass">{routes.reduce((n, r) => n + r.covered, 0)} covered</span>
                {" · "}<span className="atlas-gap">{routes.reduce((n, r) => n + r.undecided, 0)} undecided</span></p>}
              <h4>{inbound ? "Top sources" : "Top destinations"}</h4>
              {!routes.length && <p>No recorded routes</p>}
              {routes.slice(0, 8).map(route => {
                const id = inbound ? route.source : route.target;
                return <button key={id} onClick={() => select(groups.get(id))}>{groups.get(id)?.label}<b>{route.count}</b></button>;
              })}
            </section>;
          })}
          {focus.internal.length > 0 && <section>
            <h3>Internal · {records(focus.internal.reduce((n, r) => n + r.count, 0))}</h3>
            <p>Imports within {focus.label}. They are not inbound or outbound.</p>
          </section>}
          {flows && <section>
            <h3>Module focus · {count(focus.files.length, "module")}</h3>
            {focus.files.map(m => <button key={m.id} aria-label={m.path} aria-pressed={file === m}
              onClick={() => change({ ...view, selected: m.id, center: undefined, moduleFocus: true })}>{pathText(m.path)}</button>)}
          </section>}
        </> : <>
          <h2>{focus.label}</h2>
          <p>{count(focus.files.length, focus.component ? "owned module" : "module")}{!focus.component && " in this group"}</p>
          {verified && <p>{count(focus.files.reduce((n, m) => n + m.window_violations, 0), "window")} · {count(focus.files.reduce((n, m) => n + m.gap_count, 0), "gap")}</p>}
          {review && focus.component && <p>{metricText(focus.interfaces)} declared interfaces · owner
            {focus.interfaces && <strong> · {focus.interfaces.level}</strong>}</p>}
          {file && <section>
            <h3>Selected module</h3>
            <code>{pathText(file.path)}</code>
            {neighborhood && neighborhood.file !== file && <>
              <p>Center: {pathText(neighborhood.file.path)}</p>
              <button onClick={() => focusImports(file)}>Center on selected module</button>
              <button onClick={() => select(neighborhood.file)}>Return to center</button>
            </>}
            {action}
            {spatialLink}
            {node && <p>Recorded local modules: {node.incoming.length} in · {node.outgoing.length} out</p>}
            {(review || targetHeights) && <p>{metricText(file.import_targets)} import targets · file
              {file.import_targets && <strong> · {file.import_targets.level}</strong>}</p>}
            <p className={(file.physical_lines ?? 0) > data.line_limit ? "atlas-fail" : ""}>
              {file.physical_lines === null ? "Size unmeasured" : `${file.physical_lines} physical lines`}
              {(file.physical_lines ?? 0) > data.line_limit && ` · over default ${data.line_limit}`}</p>
            {verified && <>
              <span className="atlas-fail">{count(file.window_violations, "window")}</span> · <span className="atlas-gap">{count(file.gap_count, "gap")}</span>
              {!!file.window_lines.length && <p>Window lines: {file.window_lines.join(", ")}</p>}
            </>}
          </section>}
          {spatial && mutual.length > 0 && <section>
            <h3>Imports both ways · {mutual.length}</h3>
            {mutual.map(link => <button key={link.file.id} onClick={() =>
              neighborhood && neighborhood !== node ? select(link.file) : inspect(link.file)}>
              <span>↔ {pathText(link.file.path)}</span>
            </button>)}
          </section>}
          {neighborhood && <ModuleLinks node={neighborhood} select={inspect} />}
          {connections && <details><summary>Connections · {connections.incoming.length} in · {connections.outgoing.length} out</summary>
            <ModuleLinks node={connections} select={inspect} /></details>}
          {review && !district && <ReviewHints owners={owners} layer={layer} select={select} />}
          <h3>{showTargets ? "Import targets by file" : `${height} by file`}</h3>
          <div className="atlas-files">{files.map(m => <button key={m.id} aria-pressed={file === m} onClick={() => select(m)}>
            {(spatial || !layer) && <i style={{ background: scale.color(m) }} />}
            <span>{pathText(m.path)}</span><b>{showTargets ? metricText(m.import_targets) : scale.value(m) ?? "—"}</b>
          </button>)}</div>
        </>}
      </aside>}
    </div>
  </>;
}

function ColorLimit({ threshold, apply }: { threshold: number; apply(value?: number): void }) {
  const [draft, setDraft] = useState(String(threshold));
  return <label title="Display only. Leave empty to reset.">
    Color limit <input type="number" min="1" step="1" value={draft} onChange={e => setDraft(e.currentTarget.value)}
      onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); }}
      onBlur={e => {
        const value = e.currentTarget.valueAsNumber;
        if (!draft) apply();
        else if (Number.isSafeInteger(value) && value > 0 && value !== threshold) apply(value);
        setDraft(String(threshold));
      }} />
  </label>;
}

function ModuleScene({ data, flows, selected, select, children }: {
  data: AtlasData; flows: ReturnType<typeof moduleFlows>; selected?: AtlasModule;
  select(file: AtlasModule): void; children: ReactNode;
}) {
  const { nodes, connected, internal } = flows;
  const node = selected ? nodes.get(selected.id) : connected[0];
  const [query, search] = useState("");
  const [compact, setCompact] = useState(() => matchMedia("(max-width: 760px)").matches);
  useEffect(() => {
    const media = matchMedia("(max-width: 760px)");
    const resize = () => setCompact(media.matches);
    media.addEventListener("change", resize);
    return () => media.removeEventListener("change", resize);
  }, []);
  if (!node) return <p role="alert">Cannot locate the selected module.</p>;
  const term = query.trim().toLowerCase();
  const matches = term ? connected.filter(n => n.file.path.toLowerCase().includes(term)) : connected;
  const within = internal.get(node.file.id) ?? 0;
  return <>
    <div className="atlas-summary" role="status">
      <span>{connected.length} modules with local imports · {data.module_imports?.length} directed pairs</span>
      {internal.size > 0 && <span>Includes {internal.size} within the same module</span>}
      {data.partial_scope && <strong>Partial scope · results may be missing</strong>}
      {data.capped_evidence && <strong>Evidence capped</strong>}
    </div>
    <div className="atlas-body">
      <ModuleCurrents node={node} within={within} compact={compact} select={select} />
      <aside key={node.file.id} aria-label="Atlas inspector">
        <h3>Selected module</h3><code>{pathText(node.file.path)}</code>
        {children}
        {within > 0 && <p>Import records within this module: {within}</p>}
        <section>
          <label>Find a connected module <input type="search" value={query} onChange={event => search(event.currentTarget.value)} /></label>
          <select aria-label="Connected module" value={matches.includes(node) ? node.file.id : ""}
            onChange={event => {
              const next = nodes.get(event.currentTarget.value);
              if (next) select(next.file);
            }}>
            <option value="" disabled>{matches.length ? "Choose a module" : "No matching modules"}</option>
            {matches.map(({ file }) => <option key={file.id} value={file.id}>
              {file.part && !file.path.startsWith(file.part + "/") && `${file.part} · `}{file.path}
            </option>)}
          </select>
        </section>
        <ModuleLinks node={node} select={select} />
      </aside>
    </div>
  </>;
}

function ModuleLinks({ node, select }: { node: Flow; select(file: AtlasModule): void }) {
  return <>{[node.incoming, node.outgoing].map(links => <section key={links === node.incoming ? "in" : "out"}>
          <h3>{links === node.incoming ? "Inbound" : "Outbound"} · {links.length}</h3>
          {links.length > 0 && <p>Local modules · import records</p>}
          {links.map(({ file, count }) => <button key={file.id} onClick={() => select(file)}>
            <span>{pathText(file.path)}</span><b>{count}</b>
          </button>)}
        </section>)}</>;
}

function ReviewHints({ owners, layer, select }: {
  owners: Group[]; layer: "Coupling" | "API surface"; select(item: Group | AtlasModule): void;
}) {
  const ranked = useMemo(() => {
    const rows = layer === "API surface"
      ? owners.map(item => ({ item, name: item.label, metric: item.interfaces }))
      : owners.flatMap(owner => owner.files.map(item => ({ item, name: item.path, metric: item.import_targets })));
    return rows.filter(row => row.metric).sort((a, b) => (b.metric?.count ?? 0) - (a.metric?.count ?? 0));
  }, [owners, layer]);
  return <section>
    <h3>{layer === "API surface" ? "Owners by declared interfaces" : "Files by import targets"}</h3>
    <p>{ranked.length ? `Top ${Math.min(5, ranked.length)} of ${ranked.length} reported in this view` :
      "No published measurements in this view."}</p>
    {ranked.slice(0, 5).map(({ item, name, metric }) =>
      <button key={item.id} onClick={() => select(item)}>
        <span>{"parent" in item && item.part && !name.startsWith(item.part + "/") && `${item.part} · `}{pathText(name)}</span><b>{metricText(metric)}</b>
      </button>)}
    <p>Inspect callers before removing a wrapper or stub. This map has no dead-code or duplication evidence.</p>
  </section>;
}
