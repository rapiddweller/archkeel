import type { AtlasData } from "../api/studio-api.js";
import { pick, type Group } from "./chart.js";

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
