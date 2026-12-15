import type { AtlasData, AtlasModule } from "../api/studio-api.js";
import { pick, type Group, type Route } from "./chart.js";

type Link = { file: AtlasModule; count: number };
type Flow = { file: AtlasModule; incoming: Link[]; outgoing: Link[] };

export function moduleFlows(data: AtlasData) {
  const nodes = new Map<string, Flow>(data.modules.map(file => [file.id, { file, incoming: [], outgoing: [] }]));
  const internal = new Map<string, number>();
  for (const { source, target, count } of data.module_imports ?? []) {
    const from = nodes.get(source), to = nodes.get(target);
    if (!from || !to) throw new Error("Missing module import endpoint");
    if (from === to) {
      internal.set(source, count);
      continue;
    }
    from.outgoing.push({ file: to.file, count });
    to.incoming.push({ file: from.file, count });
  }
  const isConnected = (file: AtlasModule) => {
    const node = nodes.get(file.id);
    return node && (node.incoming.length || node.outgoing.length || internal.has(file.id));
  };
  const connected = [...nodes.values()].filter(node => isConnected(node.file));
  for (const { incoming, outgoing } of connected) {
    incoming.sort((a, b) => b.count - a.count);
    outgoing.sort((a, b) => b.count - a.count);
  }
  connected.sort((a, b) => a.file.path.localeCompare(b.file.path));
  return { nodes, connected, internal, isConnected };
}

export function ModuleCurrents({ node, within, compact, select }: {
  node: Flow; within: number; compact: boolean; select(file: AtlasModule): void;
}) {
  const total = (links: Link[]) => links.reduce((sum, link) => sum + link.count, 0);
  const sites = total(node.incoming) + total(node.outgoing) + within;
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
  return <section className="atlas-stage atlas-flows">
    <h2>Import Currents · {node.file.overview?.label ?? node.file.part ?? "Modules"}</h2>
    <svg viewBox={compact ? "0 0 340 610" : "0 0 1020 610"} aria-label="Local module imports">
      {side(node.incoming, true)}
      {side(node.outgoing, false)}
      <g transform={compact ? "translate(-340 0)" : undefined}>
        <rect x={386} y={245} width={248} height={114} rx={12} fill="var(--studio-sub)" stroke="var(--accent)" />
        <text x={510} y={282} textAnchor="middle">Selected module</text>
        <text x={510} y={312} textAnchor="middle">{label(node.file.path, 25)}</text>
        <text x={510} y={338} textAnchor="middle">{sites ? `${sites} import sites` : "No local links recorded"}</text>
      </g>
    </svg>
    <footer>Read {compact ? "top to bottom" : "left to right"} · strongest links by import site count · select a neighbour to follow its imports</footer>
  </section>;
}

export function ImportCurrents({ hubs, routes, focus, isolate, select }: {
  hubs: Group[]; routes: Route[]; focus: Group; isolate: boolean; select(group: Group): void;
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
        <circle cx={x} cy={y} r={r} fill={selected ? "var(--accent)" : group.volume ? "var(--pass)" : "var(--studio-panel)"}
          stroke={group.volume ? "var(--studio-bg)" : "var(--ink-muted)"} strokeWidth={2 * scale} />
        {labels.includes(points.get(group.id)) && <text x={x + side * (r + 6)} y={y + 5 + (Math.abs(x) < 110 ? Math.sign(y) * 32 : 0)} textAnchor={side > 0 ? "start" : "end"}>
          {group.label}
        </text>}
      </g>;
    })}
  </svg>;
}
