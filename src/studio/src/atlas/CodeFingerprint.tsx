import type { AtlasModule } from "../api/studio-api.js";
import { mark, pick, type Group, type Layer } from "./chart.js";

// Each ring reserves the diameter of its largest member. Adjacent chords cannot cross.
function rings<T>(items: T[], radius: (item: T) => number) {
  let outer = 0;
  const points = [];
  for (let i = 0; i < items.length;) {
    const r = radius(items[i]);
    const distance = i ? outer + r : 0;
    const count = i ? Math.min(items.length - i, Math.floor(Math.PI / Math.asin(r / distance) + 1e-10)) : 1;
    for (let j = 0; j < count; j++) {
      const angle = j * 2 * Math.PI / count;
      points.push({ item: items[i++], x: distance * Math.cos(angle), y: distance * Math.sin(angle) });
    }
    outer = distance + r;
  }
  return { points, outer };
}

export function CodeFingerprint({ groups, focus, layer, labels, select }: {
  groups: Group[]; focus: Group; layer: Layer; labels: boolean; select(item: Group | AtlasModule): void;
}) {
  const clusters = groups.map(group => {
    const { points, outer } = rings(group.files, () => 6);
    return { group, points, r: outer + Math.max(6, outer * .48) };
  });
  const { points, outer } = rings(clusters, cluster => cluster.r + 2);
  return <svg viewBox={`${-outer} ${-outer} ${2 * outer} ${2 * outer}`} aria-label="Code Fingerprint">
    {points.map(({ item: { group, points: files, r }, x, y }) =>
      <g key={group.id} transform={`translate(${x} ${y})`} {...pick(group.label, () => select(group))}>
        <title>{group.label} · {files.length} modules</title>
        <circle r={r} fill="var(--studio-panel)" stroke={focus === group ? "var(--accent)" : "var(--line-strong)"}
          strokeWidth={focus === group ? 2 : .6} />
        {files.map(({ item, x, y }) =>
          <circle key={item.id} cx={x} cy={y} onClick={event => { event.stopPropagation(); select(item); }}
            r={item.physical_lines === null ? 2 : 2.5 + Math.min(2.8, Math.sqrt(item.physical_lines) / 8)}
            fill={mark(item, layer)}>
            <title>{item.path} · {item.physical_lines ?? "Unmeasured"}</title>
          </circle>)}
        {labels && <text textAnchor="middle" y={r * .85} style={{ fontSize: Math.min(outer / 15, r * .225) }}>
          {group.label.length > 7 ? "…" + group.label.slice(-6) : group.label}
        </text>}
      </g>)}
  </svg>;
}
