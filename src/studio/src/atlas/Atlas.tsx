import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { fetchAtlas, type AtlasData, type AtlasModule } from "../api/studio-api.js";
import { groupsFor, layers, metricText, type Group, type Layer } from "./chart.js";
import { CodeFingerprint } from "./CodeFingerprint.js";
import { CodeSkyline } from "./CodeSkyline.js";
import { CodeStrata } from "./CodeStrata.js";
import { ImportCurrents } from "./ImportCurrents.js";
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

export function useAtlas(snapshot: string) {
  const [result, setResult] = useState<AtlasData | string>();
  useEffect(() => {
    let active = true;
    fetchAtlas(snapshot).then(data => {
      if (active) setResult(data);
    }, () => {
      if (active) setResult("Cannot read this snapshot. Refresh Studio.");
    });
    return () => { active = false; };
  }, [snapshot]);
  return result;
}

export function Atlas({ snapshot, close }: { snapshot: string; close(): void }) {
  const result = useAtlas(snapshot);
  const [mode, setMode] = useState<Mode>("Currents");
  return <section className="atlas" aria-label="Atlas">
    <nav className="studio-seg" aria-label="Atlas views">
      <button onClick={close}>← Back to Explore</button>
      <strong>Atlas</strong>
      {modes.map(name => <button key={name} aria-pressed={mode === name} onClick={() => setMode(name)}>{name}</button>)}
      <small title={snapshot}>Repository snapshot · {snapshot.slice(0, 8)}</small>
    </nav>
    {typeof result === "object" ? <Scene data={result} mode={mode} /> :
      <p role="status">{result ?? "Loading snapshot…"}</p>}
  </section>;
}

function Scene({ data, mode }: { data: AtlasData; mode: Mode }) {
  const groups = useMemo(() => groupsFor(data), [data]);
  const hubs = useMemo(() => [...groups.values()].filter(g => g.volume)
    .sort((a, b) => b.volume - a.volume), [groups]);
  const owners = useMemo(() => [...groups.values()].filter(g => g.files.length)
    .sort((a, b) => b.files.length - a.files.length), [groups]);
  const [selection, select] = useState<Group | AtlasModule>();
  const [layer, setLayer] = useState<Layer>("Windows");
  const [labels, setLabels] = useState(true);
  const [isolate, setIsolate] = useState(false);
  const currents = mode === "Currents";
  const strata = mode === "Strata";
  const review = !currents && !strata && (layer === "Coupling" || layer === "API surface");
  const [attention, setAttention] = useState(false);
  const [reset, setReset] = useState(0);
  const choices = currents ? hubs : owners;
  const chosen = selection && ("parent" in selection ? groups.get(selection.parent) : selection);
  const focus = chosen && choices.includes(chosen) ? chosen : choices[0];
  const files = useMemo(() => review && layer === "Coupling"
    ? [...(focus?.files ?? [])].sort((a, b) => (b.import_targets?.count ?? -1) - (a.import_targets?.count ?? -1))
    : focus?.files ?? [], [review, layer, focus]);
  const file = selection && "parent" in selection ? selection : files[0];
  const inspector = useRef<HTMLElement>(null);
  useEffect(() => { inspector.current?.scrollTo(0, 0); }, [mode, selection]);
  const verified = data.total_violations !== null;
  const missing = data.modules.filter(m => m.physical_lines === null).length;
  const located = data.modules.reduce((n, m) => n + m.window_violations + m.gap_count, 0);
  const unlocated = (data.total_window_violations ?? 0) + (data.total_gaps ?? 0) - located;
  return <>
    <div className="atlas-summary" role="status">
      <span>{count(data.components.length, "component")} · {count(data.modules.length, "module")}</span>
      {verified ? <>
        <span className={data.total_violations ? "atlas-fail" : ""}>{count(data.total_violations, "violation")} · {count(data.total_window_violations, "window")}</span>
        <span>{count(data.total_gaps, "gap")}</span>
      </> : <strong>No verification · windows and gaps unavailable</strong>}
      {data.partial_scope && <strong>Partial scope · results may be missing</strong>}
      {data.capped_evidence && <strong>Evidence capped</strong>}
      {missing > 0 && <strong>{missing} unmeasured · no line count</strong>}
      {unlocated > 0 && <strong>{unlocated} windows or gaps without a unique module</strong>}
    </div>
    <div className="atlas-body">
      <section className="atlas-stage">
        <header className="studio-seg">
          <h2>{titles[mode]}</h2>
          {currents ? <>
            <button aria-pressed={!isolate} onClick={() => setIsolate(false)}>All routes</button>
            <button aria-pressed={isolate} onClick={() => setIsolate(true)}>Isolate</button>
          </> : strata ? <>
            <button disabled={!verified} aria-pressed={attention} onClick={() => setAttention(!attention)}>Only what needs attention</button>
            <button aria-pressed={labels} onClick={() => setLabels(!labels)}>Labels</button>
            <button onClick={() => setReset(reset + 1)}>Reset view</button>
          </> : <>
            {mode === "Fingerprint" && <button aria-pressed={labels} onClick={() => setLabels(!labels)}>Labels</button>}
            {layers.map(name => {
              const disabled = !verified && (name === "Windows" || name === "Gaps");
              return <button key={name} disabled={disabled} aria-pressed={!disabled && layer === name}
                onClick={() => setLayer(name)}>{name}</button>;
            })}
          </>}
        </header>
        {!focus ? <p>{currents ? "No measured component imports in this snapshot." : "No modules in this snapshot."}</p> :
          currents ? <ImportCurrents hubs={hubs} routes={data.currents} focus={focus} isolate={isolate} select={select} /> :
          strata ? <CodeStrata key={reset} data={data} owners={owners} selected={file} select={select}
            labels={labels} attention={attention && verified} /> :
          mode === "Skyline" ? <CodeSkyline groups={owners} selected={file} layer={layer} select={select} /> :
          <CodeFingerprint groups={owners} focus={focus} labels={labels} layer={layer} select={select} />}
        <footer>{currents ? <>
          Node size and line width show import counts
          <span className="atlas-pass">● Inbound</span><span className="atlas-accent">● Outbound</span>
          <span>↻ Internal</span>
        </> : strata ? <>
          {missing === data.modules.length ? "Flat outlines · no file sizes in snapshot" : "Height = physical lines"} · Deck order is for display
          <span className="atlas-pass">┃ Cross-deck imports</span>
          <span className="atlas-accent">● Selected</span>
          {verified && <><span className="atlas-fail">● Windows</span><span className="atlas-gap">● Gaps · ┃ Undecided access</span></>}
          {missing > 0 && <span>○ Unmeasured</span>}
        </> : <>
          {mode === "Fingerprint" ? "One dot per module · grouped by owner" :
            missing === data.modules.length ? "Flat tiles · no file sizes in snapshot" : "Tower height = physical lines"}
          {review ? <>
            <span>Review hints · {layer === "Coupling" ? "distinct import targets per file" : "declared interfaces per owner"}</span>
            <span className="atlas-gap">● Warning</span>
            <span className="atlas-accent">● High or critical</span>
            <span>○ Unknown or unavailable · ≥ lower bound</span>
          </> : <>
          {verified && <span className={layer === "Windows" ? "atlas-fail" : "atlas-gap"}>● {layer}</span>}
          <span className="atlas-accent">● Over 500 lines</span>
          {missing > 0 && <span>○ Unmeasured</span>}
          </>}
        </>}</footer>
      </section>
      {focus && <aside ref={inspector} aria-label="Atlas inspector">
        <h3>Inspector</h3>
        <select aria-label="Component" value={focus.id} onChange={event => select(groups.get(event.target.value))}>
          {choices.map(g => <option key={g.id} value={g.id}>{g.label} · {currents ? g.volume : g.files.length}</option>)}
        </select>
        {currents ? <>
          <h2>{focus.label}</h2>
          <p>{count(focus.volume, "import")} {focus.volume === hubs[0].volume && <b className="atlas-accent">· Top hub</b>}</p>
          {(["inbound", "outbound"] as const).map(direction => {
            const routes = focus[direction];
            const inbound = direction === "inbound";
            return <section key={direction}>
              <h3>{inbound ? "Inbound" : "Outbound"} · {count(routes.reduce((n, r) => n + r.count, 0), "import")}</h3>
              {verified && <p>Access records<br />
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
            <h3>Internal · {count(focus.internal.reduce((n, r) => n + r.count, 0), "import")}</h3>
            <p>Imports between modules of {focus.label}. They are not inbound or outbound.</p>
          </section>}
        </> : <>
          <h2>{focus.label}</h2>
          <p>{count(focus.files.length, "owned module")}</p>
          {verified && <p>{count(focus.files.reduce((n, m) => n + m.window_violations, 0), "window")} · {count(focus.files.reduce((n, m) => n + m.gap_count, 0), "gap")}</p>}
          {review && <p>{metricText(focus.interfaces)} declared interfaces · owner
            {focus.interfaces && <strong> · {focus.interfaces.level}</strong>}</p>}
          {file && <section>
            <h3>Selected module</h3>
            <code>{pathText(file.path)}</code>
            {review && <p>{metricText(file.import_targets)} import targets · file
              {file.import_targets && <strong> · {file.import_targets.level}</strong>}</p>}
            <p className={(file.physical_lines ?? 0) > 500 ? "atlas-accent" : ""}>
              {file.physical_lines === null ? "Size unmeasured" : `${file.physical_lines} physical lines`}</p>
            {verified && <>
              <span className="atlas-fail">{count(file.window_violations, "window")}</span> · <span className="atlas-gap">{count(file.gap_count, "gap")}</span>
              {!!file.window_lines.length && <p>Window lines: {file.window_lines.join(", ")}</p>}
            </>}
          </section>}
          {review && <ReviewHints owners={owners} layer={layer} select={select} />}
          <h3>{review && layer === "Coupling" ? "Import targets by file" :
            focus.files[0]?.physical_lines == null ? "Modules" : "Largest files first"}</h3>
          {files.map(m => <button key={m.id} aria-pressed={file === m} onClick={() => select(m)}>
            <span>{pathText(m.path)}</span><b>{review && layer === "Coupling" ? metricText(m.import_targets) : m.physical_lines ?? "—"}</b>
          </button>)}
        </>}
      </aside>}
    </div>
  </>;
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
    <p>{ranked.length ? `Top ${Math.min(5, ranked.length)} of ${ranked.length} measured in this view` :
      "No published measurements in this view."}</p>
    {ranked.slice(0, 5).map(({ item, name, metric }) =>
      <button key={item.id} onClick={() => select(item)}>
        <span>{pathText(name)}</span><b>{metricText(metric)}</b>
      </button>)}
    <p>Inspect callers before removing a wrapper or stub. This map has no dead-code or duplication evidence.</p>
  </section>;
}
