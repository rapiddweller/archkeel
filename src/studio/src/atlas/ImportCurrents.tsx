import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { AtlasData, AtlasModule } from "../api/studio-api.js";
import { pick, type Group } from "./chart.js";

type Link = { file: AtlasModule; count: number };

function moduleFlows(data: AtlasData) {
  const nodes = new Map(data.modules.map(file => [file.id, {
    file, incoming: new Array<Link>(), outgoing: new Array<Link>(), sites: 0, internal: 0,
  }]));
  for (const { source, target, count } of data.module_imports ?? []) {
    const from = nodes.get(source), to = nodes.get(target);
    if (!from || !to) throw new Error("Missing module import endpoint");
    from.sites += count;
    if (from === to) {
      from.internal += count;
      continue;
    }
    from.outgoing.push({ file: to.file, count });
    to.incoming.push({ file: from.file, count });
    to.sites += count;
  }
  const ranked = [...nodes.values()].filter(node => node.sites).sort((a, b) => b.sites - a.sites);
  for (const node of ranked) {
    node.incoming.sort((a, b) => b.count - a.count);
    node.outgoing.sort((a, b) => b.count - a.count);
  }
  const internal = ranked.filter(node => node.internal).length;
  return { nodes, ranked, internal };
}

export function ModuleCurrents({ data, selected, select, children }: {
  data: AtlasData; selected?: AtlasModule; select(file: AtlasModule): void; children: ReactNode;
}) {
  const { nodes, ranked, internal } = useMemo(() => moduleFlows(data), [data]);
  const node = selected ? nodes.get(selected.id) : ranked[0];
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
  const matches = term ? ranked.filter(n => n.file.path.toLowerCase().includes(term)) : ranked;
  const peak = Math.max(node.incoming[0]?.count ?? 0, node.outgoing[0]?.count ?? 0, 1);
  const label = (path: string, width: number) => {
    const name = path.split("/").slice(-2).join("/");
    return name.length > width ? `…${name.slice(1 - width)}` : name;
  };
  function side(links: Link[], incoming: boolean) {
    const shown = links.slice(0, compact ? 2 : 8);
    const x = compact ? 26 : incoming ? 18 : 714;
    return <g>
      <text x={x} y={compact && !incoming ? 590 : 30}>{incoming ? "Imports this module" : "Imported by this module"} · {shown.length}/{links.length}</text>
      {shown.map(({ file, count }, i) => {
        const y = compact ? (incoming ? 166 - i * 74 : 438 + i * 74) : 302 + (i - (shown.length - 1) / 2) * 67;
        const color = incoming ? "var(--pass)" : "var(--accent)";
        const branch = i ? 10 : 330;
        return <g key={file.id}>
          <path d={compact ? `M170 ${y} H${branch} V302 H170` : incoming ?
            `M306 ${y} C350 ${y} 350 302 386 302` : `M634 302 C670 302 670 ${y} 714 ${y}`}
            fill="none" stroke={color} strokeOpacity=".7" strokeWidth={1 + 9 * Math.sqrt(count / peak)} />
          <g {...pick(`${file.path} · ${count} import sites`, () => select(file))}>
            <title>{file.path} · {count} import sites</title>
            <rect x={x} y={y - 25} width={288} height={50} rx={8} fill="var(--studio-panel)" stroke={color} />
            <text x={x + 12} y={y - 3}>{label(file.path, 30)}</text>
            <text x={x + 12} y={y + 16}>→ {count} {count === 1 ? "site" : "sites"}</text>
          </g>
        </g>;
      })}
    </g>;
  }
  return <>
    <div className="atlas-summary" role="status">
      <span>{ranked.length} modules with local imports · {data.module_imports?.length} directed pairs</span>
      {internal > 0 && <span>Includes {internal} within the same module</span>}
      {data.partial_scope && <strong>Partial scope · results may be missing</strong>}
      {data.capped_evidence && <strong>Evidence capped</strong>}
    </div>
    <div className="atlas-body">
      <section className="atlas-stage">
        <h2>Import Currents · {node.file.part ?? "Modules"}</h2>
        <svg viewBox={compact ? "0 0 340 610" : "0 0 1020 610"} aria-label="Local module imports">
          {side(node.incoming, true)}
          {side(node.outgoing, false)}
          <g transform={compact ? "translate(-340 0)" : undefined}>
          <rect x={386} y={245} width={248} height={114} rx={12} fill="var(--studio-sub)" stroke="var(--accent)" />
          <text x={510} y={282} textAnchor="middle">Selected module</text>
          <text x={510} y={312} textAnchor="middle">{label(node.file.path, 25)}</text>
          <text x={510} y={338} textAnchor="middle">{node.sites ? `${node.sites} import sites` : "No local links recorded"}</text>
          </g>
        </svg>
        <footer>Read {compact ? "top to bottom" : "left to right"} · strongest links by import site count · select a neighbour to follow its imports</footer>
      </section>
      <aside key={node.file.id} aria-label="Atlas inspector">
        <h3>Selected module</h3><code>{node.file.path}</code>
        {children}
        {node.internal > 0 && <p>Import sites within this module: {node.internal}</p>}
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
        {[node.incoming, node.outgoing].map(links => <section key={links === node.incoming ? "in" : "out"}>
          <h3>{links === node.incoming ? "Inbound" : "Outbound"} · {links.length}</h3>
          {links.map(({ file, count }) => <button key={file.id} onClick={() => select(file)}>
            <span>{file.path}</span><b>{count}</b>
          </button>)}
        </section>)}
      </aside>
    </div>
  </>;
}

export function ImportCurrents({ hubs, routes, focus, isolate, select }: {
  hubs: Group[]; routes: AtlasData["currents"]; focus: Group; isolate: boolean; select(group: Group): void;
}) {
  const nodes = hubs.map((group, i) => {
    const angle = 2 * Math.PI * i / hubs.length;
    return { group, x: 222 * Math.cos(angle), y: 222 * Math.sin(angle) };
  });
  const points = new Map(nodes.map(node => [node.group.id, node]));
  const peak = routes.reduce((max, r) => Math.max(max, r.count), 1);
  const scale = Math.min(1, 36 / nodes.length);
  const labels = [points.get(focus.id)];
  for (const node of nodes) {
    if (labels.length < 16 && !labels.some(other => other && (other.x >= 0) === (node.x >= 0)
      && Math.abs(other.y - node.y) < 22)) labels.push(node);
  }
  const halfWidth = labels.reduce((width, node) => node
    ? Math.max(width, Math.abs(node.x) + 32 + node.group.label.length * 9) : width, 390);
  return <svg viewBox={`${-halfWidth} -280 ${2 * halfWidth} 560`} aria-label="Import Currents">
    <circle r="222" fill="var(--studio-panel)" stroke="var(--studio-line)" strokeWidth="6" />
    {routes.map(route => {
      const a = points.get(route.source), b = points.get(route.target);
      const internal = a === b, incoming = !internal && b?.group === focus, active = b?.group === focus || a?.group === focus;
      if (!a || !b || (!active && isolate)) return null;
      const curve = internal ?
        `C${a.x * .58 - a.y * .2},${a.y * .58 + a.x * .2} ${a.x * .58 + a.y * .2},${a.y * .58 - a.x * .2}` :
        `Q${(a.y - b.y) / 10},${(b.x - a.x) / 10}`;
      return <path key={JSON.stringify([route.source, route.target])}
        d={`M${a.x},${a.y} ${curve} ${b.x},${b.y}`} fill="none"
        stroke={!active || internal ? "var(--ink-muted)" : incoming ? "var(--pass)" : "var(--accent)"}
        strokeOpacity={active ? .78 : .24} strokeWidth={1 + 13 * Math.sqrt(route.count / peak)}>
        <title>{internal ? `${a.group.label} internal` : `${a.group.label} → ${b.group.label}`} · {route.count} imports</title>
      </path>;
    })}
    {nodes.map(({ group, x, y }) => {
      const selected = group === focus;
      const r = scale * (6 + 12 * Math.sqrt(group.volume / hubs[0].volume));
      const side = x >= 0 ? 1 : -1;
      return <g key={group.id} {...pick(group.label, () => select(group))}>
        <title>{group.label} · {group.volume} imports</title>
        <circle cx={x} cy={y} r={r} fill={selected ? "var(--accent)" : "var(--pass)"}
          stroke="var(--studio-bg)" strokeWidth={2 * scale} />
        {labels.includes(points.get(group.id)) && <text x={x + side * (r + 6)} y={y + 5 + (Math.abs(x) < 110 ? Math.sign(y) * 32 : 0)} textAnchor={side > 0 ? "start" : "end"}>
          {group.label}
        </text>}
      </g>;
    })}
  </svg>;
}
