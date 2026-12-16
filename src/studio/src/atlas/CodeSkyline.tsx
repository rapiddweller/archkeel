import type { AtlasModule } from "../api/studio-api.js";
import { mark, metricText, pick, type Group, type Layer, type TowerScale } from "./chart.js";

export function CodeSkyline({ groups, selected, layer, select, scale }: {
  groups: Group[]; selected?: AtlasModule; layer: Layer; select(file: AtlasModule): void; scale: TowerScale;
}) {
  const height = Math.min(scale.scaled ? 12 : 5, Math.sqrt(groups[0].files.length));
  const plots = groups.map(group => {
    const side = Math.ceil(Math.sqrt(group.files.length));
    const roof = height * scale.height(group.files[0]);
    return { group, side, roof, width: 2 * side + 1, depth: side + roof + 1 };
  });
  const limit = Math.sqrt(plots.reduce((sum, p) => sum + p.width * p.depth, 0) * 1.65);
  let left = 0, top = 0, bottom = 0, right = 0;
  const districts = plots.map(plot => {
    if (left && left + plot.width > limit) { left = 0; top = bottom; }
    const x = left + plot.width / 2, y = top + plot.roof + 1;
    left += plot.width;
    right = Math.max(right, left);
    bottom = Math.max(bottom, top + plot.depth);
    return { ...plot, x, y };
  });
  return <svg viewBox={`0 0 ${right} ${bottom}`} aria-label="Code Skyline">
    {districts.map(({ group, x, y, side }) => {
      // Fill the rear diagonals first so that a shorter tower never hides behind a taller one.
      const slots = Array.from({ length: side * side }, (_, i) =>
        ({ u: i % side, v: Math.floor(i / side) })).sort((a, b) => a.u + a.v - b.u - b.v);
      return <g key={group.id} transform={`translate(${x} ${y})`}>
        <title>{group.label}</title>
        <path d={`M0,-.5 l${side},${side / 2} l${-side},${side / 2} l${-side},${-side / 2} Z`}
          fill="var(--studio-sub)" stroke="var(--line-strong)" strokeWidth=".04" />
        {group.files.map((file, i) => {
          const { u, v } = slots[i];
          const value = scale.value(file);
          const h = scale.height(file) * height;
          const unknown = value == null;
          return <g key={file.id} aria-current={file === selected || undefined}
            transform={`translate(${u - v} ${(u + v) / 2})`} fill={mark(file, layer, group, scale)}
            stroke={file === selected ? "var(--ink)" : unknown ? "var(--ink-muted)" : "var(--studio-bg)"}
            strokeWidth={file === selected ? .11 : .04} strokeDasharray={scale.lowerBound(file) ? ".15 .08" : undefined}
            {...pick(file.path, () => select(file))}>
            <title>{`${group.label} · ${file.path} · ${scale.targets ? metricText(file.import_targets) : value ?? "Unmeasured"} ${scale.unit}`}</title>
            <path d={`M-.84,0 V${-h} l.84,.42 v${h} Z`} />
            <path d={`M.84,0 V${-h} l-.84,.42 v${h} Z`} style={{ filter: "brightness(.68)" }} />
            <path d="M0,-.42 L.84,0 0,.42 -.84,0 Z" fill={unknown ? "transparent" : undefined}
              transform={`translate(0 ${-h})`} style={{ filter: "brightness(1.2)" }} />
          </g>;
        })}
      </g>;
    })}
  </svg>;
}
