import type { AtlasModule } from "../api/studio-api.js";
import { mark, pick, type Group, type Layer } from "./chart.js";

// One unit is the distance between neighbours on a hexagonal grid.
function mosaic(group: Group, font: number) {
  const count = group.files.length;
  const width = font * (.62 * group.label.length + 1.4);
  const pill = count >= 10 && width <= 1.1 * Math.sqrt(count) ? width : 0;
  const limit = Math.ceil(Math.sqrt(count)) + 1;
  const cells = [];
  for (let row = -limit; row <= limit; row++) {
    const y = row * Math.sqrt(3) / 2;
    for (let col = -limit; col <= limit; col++) {
      const x = col + (row % 2) / 2;
      if (pill && Math.abs(y) < font + .5 && Math.abs(x) < pill / 2 + .5) continue;
      cells.push({ x, y, distance: Math.hypot(x, y) });
    }
  }
  const dots = cells.sort((a, b) => a.distance - b.distance).slice(0, count);
  const r = dots[count - 1].distance + .9;
  return { group, dots, pill, r, x: 0, y: 0 };
}

function pack(groups: Group[]) {
  const font = Math.sqrt(groups.reduce((sum, g) => sum + g.files.length, 0)) / 38;
  const clusters = groups.map(group => mosaic(group, font));
  // Round each strip outwards, so even the arcs between samples cannot overlap.
  const step = .1;
  const radius = Math.ceil(1.5 * Math.sqrt(clusters.reduce((sum, c) => sum + c.r ** 2, 0)) / step);
  const sides = [true, false].map(vertical => ({
    vertical,
    low: new Float64Array(2 * radius).fill(-Infinity),
    high: new Float64Array(2 * radius).fill(-Infinity),
  }));
  for (const cluster of clusters) {
    const half = Math.ceil(cluster.r / step);
    const arc = Array.from({ length: 2 * half }, (_, i) => {
      const dx = Math.floor(Math.abs(i - half + .5));
      return Math.ceil(Math.sqrt((cluster.r / step) ** 2 - dx ** 2));
    });
    let best = Infinity;
    for (const { vertical, low, high } of sides) {
      const end = low.length - arc.length;
      const stride = Math.max(1, Math.ceil(end / 256));
      let sideBest = Infinity, bestIndex = 0;
      const place = (j: number) => {
        const along = j + half - radius;
        let a = 0, b = 0;
        for (let i = 0; i < arc.length; i++) {
          a = Math.max(a, low[j + i] + arc[i]);
          b = Math.max(b, high[j + i] + arc[i]);
        }
        const across = a < b ? -a : b;
        const x = vertical ? along : across;
        const y = vertical ? across : along;
        const score = x * x + 1.8 * y * y;
        if (score < sideBest) {
          sideBest = score;
          bestIndex = j;
        }
        if (score < best) {
          best = score;
          cluster.x = x;
          cluster.y = y;
        }
      };
      for (let j = 0; j <= end; j += stride) place(j);
      const start = Math.max(0, bestIndex - stride + 1);
      const stop = Math.min(end, bestIndex + stride - 1);
      for (let j = start; j <= stop; j++) {
        if (j % stride !== 0) place(j);
      }
    }
    for (const { vertical, low, high } of sides) {
      const start = radius + (vertical ? cluster.x : cluster.y) - half;
      const across = vertical ? cluster.y : cluster.x;
      // Only the part inside the search range can constrain the next placement.
      for (let i = Math.max(0, -start); i < arc.length && start + i < low.length; i++) {
        low[start + i] = Math.max(low[start + i], arc[i] - across);
        high[start + i] = Math.max(high[start + i], arc[i] + across);
      }
    }
    cluster.x *= step;
    cluster.y *= step;
  }
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const { x, y, r } of clusters) {
    left = Math.min(left, x - r);
    top = Math.min(top, y - r);
    right = Math.max(right, x + r);
    bottom = Math.max(bottom, y + r);
  }
  return { clusters, font, viewBox: `${left} ${top} ${right - left} ${bottom - top}` };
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
