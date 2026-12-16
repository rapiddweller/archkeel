import { useLayoutEffect, useMemo, useRef } from "react";
import type { AtlasData, AtlasModule } from "../api/studio-api.js";
import { groupRoutes, type Flow, type Group, type TowerScale } from "./chart.js";

interface Props {
  data: AtlasData;
  owners: Group[];
  focus: Group;
  scale: TowerScale;
  selected?: AtlasModule;
  select(file: AtlasModule): void;
  focusImports?(file: AtlasModule): void;
  labels: boolean;
  attention: boolean;
  neighborhood?: Flow;
  district?: boolean;
  connections?: Flow;
}

interface Point { x: number; y: number }
interface Site extends Point { deck: number }
interface Tower extends Site { file: AtlasModule; radius: number }
interface Hit { file: AtlasModule; path: Path2D }

function layout(owners: Group[], data: AtlasData, neighborhood?: Flow, district?: Group) {
  const components = new Map(data.components.map(c => [c.id, c]));
  const buckets = new Map<string, { name: string; groups: Group[] }>();
  const batch = Math.ceil(owners.length / 3);
  let structural = false;
  if (neighborhood) {
    const { file, incoming, outgoing } = neighborhood;
    return {
      structural: false, halfWidth: 400, routes: [],
      decks: [
        { name: "Consumers", files: incoming.map(link => link.file) },
        { name: "Center", files: [file] },
        { name: "Dependencies", files: outgoing.map(link => link.file) },
      ].map(({ name, files }, deck) => {
        const across = Math.max(1, Math.ceil(Math.sqrt(files.length * 3)));
        const rows = Math.max(1, Math.ceil(files.length / across));
        const width = Math.min(125, 740 / across), depth = Math.min(110, 180 / rows);
        const towers = files.map((item, i) => ({
          file: item, deck, radius: Math.min(width, depth) * .32,
          x: (i % across - (Math.min(across, files.length - Math.floor(i / across) * across) - 1) / 2) * width,
          y: (Math.floor(i / across) - (rows - 1) / 2) * depth,
        }));
        return { name, groups: [], towers };
      }),
    };
  }
  (district ? [district] : owners).forEach((owner, i) => {
    const component = components.get(owner.id);
    if (component && !component.layer && !component.part) structural = true;
    const name = !component ? owner.label : component.layer ? `Layer · ${component.part ? component.part + " / " : ""}${component.layer}` :
      component?.part ? `Part · ${component.part}` : `Structural tier ${1 + Math.floor(i / batch)}`;
    const key = component ? `component:${name}` : `group:${owner.id}`;
    const bucket = buckets.get(key) ?? { name, groups: [] };
    bucket.groups.push(owner);
    buckets.set(key, bucket);
  });
  const ports = new Map<string, Site>();
  const halfWidth = district ? 190 : Math.max(400, buckets.size * 90);
  const decks = Array.from(buckets.values(), ({ name, groups }, deck) => {
    const columns = Math.min(groups.length, Math.ceil(Math.sqrt(groups.length * 4)));
    const rows = Math.ceil(groups.length / columns);
    const width = (halfWidth - 24) * 2 / columns;
    const depth = 180 / rows;
    const towers: Tower[] = [];
    groups.forEach((group, i) => {
      const left = 24 - halfWidth + i % columns * width;
      const back = -90 + Math.floor(i / columns) * depth;
      ports.set(group.id, { deck, x: left + width / 2, y: back });
      const count = group.files.length;
      const across = Math.min(count, Math.ceil(Math.sqrt(count * width / depth)));
      const down = Math.ceil(count / across);
      const radius = Math.min(width / across, depth / down) * .34;
      // Keep the same address when the user compares two heights.
      const files = [...group.files].sort((a, b) => a.path.localeCompare(b.path));
      files.forEach((file, j) => towers.push({
        file, deck, radius,
        x: left + (j % across + .5) * width / across,
        y: back + (Math.floor(j / across) + .5) * depth / down,
      }));
    });
    return { name, groups, towers };
  });
  const routes = groupRoutes(data).flatMap(route => {
    const from = ports.get(route.source);
    const to = ports.get(route.target);
    return from && to && from.deck !== to.deck ? [{ from, to, route }] : [];
  });
  return { decks, routes, structural, halfWidth };
}

function polygon(points: Point[]) {
  const path = new Path2D();
  for (const point of points) path.lineTo(point.x, point.y);
  path.closePath();
  return path;
}

const initial = { angle: .31, tilt: .31, zoom: 1, x: 0, y: 0 };
const labelWidth = (w: number, labels: boolean) => labels && w > 580 ? Math.min(174, w * .2) : 0;

function draw(ctx: CanvasRenderingContext2D, model: ReturnType<typeof layout>, view: typeof initial, props: Props, reveal = 1) {
  const { labels, attention, selected, focus, data, scale: heights } = props;
  const { canvas } = ctx;
  const style = getComputedStyle(canvas);
  const token = (name: string) => style.getPropertyValue(`--${name}`).trim();
  const ink = token("ink"), muted = token("ink-muted"), surface = token("surface-0");
  const teal = token("pass"), copper = token("accent"), line = token("line-strong");
  const fail = token("fail"), gap = token("unknown");
  const { clientWidth: w, clientHeight: h } = canvas;
  const { decks, routes, halfWidth } = model;
  const local = props.neighborhood;
  const links = props.connections;
  const anchors = new Map<AtlasModule, Point>();
  const rail = labelWidth(w, labels && !props.district);
  const spacing = halfWidth > 400 ? 186 : 224;
  const span = (decks.length - 1) * spacing;
  const cos = Math.cos(view.angle), sin = Math.sin(view.angle);
  const rise = Math.cos(view.tilt), pitch = Math.sin(view.tilt);
  const wide = halfWidth * Math.abs(cos) + 112 * Math.abs(sin);
  const deep = halfWidth * Math.abs(sin) + 112 * Math.abs(cos);
  const scale = view.zoom * Math.min(
    (w - rail - 18) / (2 * wide), (h - 18) / ((span + 84) * rise + 2 * deep * pitch));
  const depth = ({ x, y }: Point) => x * sin + y * cos;
  function project(p: Site, height = 0): Point {
    return {
      x: (w + rail) / 2 + view.x + scale * (p.x * cos - p.y * sin),
      y: h / 2 + view.y + scale * (depth(p) * pitch + (p.deck * spacing - span / 2 + 38 - height) * rise),
    };
  }
  function corners(center: Site, dx: number, dy: number, height = 0) {
    return [[-dx, -dy], [dx, -dy], [dx, dy], [-dx, dy]].map(([x, y]) =>
      project({ x: center.x + x, y: center.y + y, deck: center.deck }, height));
  }
  function stroke(path: Path2D, color: string, width: number, opacity: number) {
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.globalAlpha = opacity;
    ctx.stroke(path);
  }
  function fill(path: Path2D, color: string, opacity: number) {
    ctx.fillStyle = color;
    ctx.globalAlpha = opacity;
    ctx.fill(path);
  }
  ctx.clearRect(0, 0, w, h);
  ctx.lineJoin = "round";
  function connection(a: Point, b: Point, color: string, width: number, opacity: number) {
    const path = new Path2D();
    const dx = b.x - a.x, dy = b.y - a.y;
    const bend = Math.min(.18, 54 / Math.max(1, Math.hypot(dx, dy)));
    path.moveTo(a.x, a.y);
    path.quadraticCurveTo(a.x + dx / 2 - dy * bend, a.y + dy / 2 + dx * bend, b.x, b.y);
    stroke(path, color, width, opacity * reveal);
  }
  if (local) {
    const center = project(decks[1].towers[0]);
    for (const deck of [0, 2]) {
      for (const tower of decks[deck].towers) {
        const end = project(tower);
        if (deck === 0) connection(end, center, teal, 1.5, .65);
        else connection(center, end, copper, 1.5, .65);
      }
    }
  }
  for (const { from, to, route } of links ? [] : routes) {
    const a = project(from), b = project(to);
    const path = new Path2D();
    path.moveTo(a.x, a.y);
    const mid = (a.y + b.y) / 2 + from.x * .06 * scale;
    path.bezierCurveTo(a.x, mid, b.x, mid, b.x, b.y);
    const active = focus.id === route.source || focus.id === route.target;
    const undecided = data.total_violations !== null && "undecided" in route && route.undecided > 0;
    const color = undecided ? gap : focus.id === route.source ? copper : teal;
    const opacity = attention && !undecided ? .08 : active || undecided ? .95 : .14;
    stroke(path, color, 5, opacity * .12);
    stroke(path, color, Math.min(3, 1 + Math.log10(route.count)), opacity);
  }
  const hits: Hit[] = [];
  let lastLabel = -Infinity;
  for (let deck = decks.length - 1; deck >= 0; deck--) {
    const { towers, name, groups } = decks[deck];
    const origin = { deck, x: 0, y: 0 };
    const rim = corners(origin, halfWidth, 112);
    const plate = polygon(rim);
    stroke(polygon(corners(origin, halfWidth, 112, -6)), teal, 1, .34);
    fill(plate, teal, .11);
    stroke(plate, teal, 1.4, .75);
    const grid = new Path2D();
    for (let x = 40 - halfWidth; x < halfWidth; x += 40) {
      const a = project({ x, y: -112, deck }), b = project({ x, y: 112, deck });
      grid.moveTo(a.x, a.y);
      grid.lineTo(b.x, b.y);
    }
    stroke(grid, teal, .8, .26);
    // Disjoint square footprints can overlap on screen only in this quadrant order.
    const order = (p: Point) => p.x * Math.sign(sin) + p.y * Math.sign(cos);
    for (const tower of [...towers].sort((a, b) => order(a) - order(b))) {
      const { file, radius } = tower;
      const value = heights.value(file);
      const top = 72 * heights.height(file);
      const base = corners(tower, radius, radius);
      const roof = corners(tower, radius, radius, top);
      const hasWindow = data.total_violations !== null && file.window_violations > 0;
      const hasGap = data.total_gaps !== null && file.gap_count > 0;
      const color = heights.color(file) ?? line;
      const dim = attention && !hasWindow && !hasGap;
      const alpha = dim ? .09 : 1;
      const path = polygon(roof);
      const outline = new Path2D(path);
      for (let i = 0; i < 4; i++) {
        const j = (i + 1) % 4;
        if (base[i].x <= base[j].x) continue;
        const side = polygon([base[i], base[j], roof[j], roof[i]]);
        outline.addPath(side);
        fill(side, surface, alpha);
        fill(side, color, alpha * (i % 2 ? .52 : .82));
        stroke(side, color, .8, alpha * .84);
      }
      if (value != null) {
        fill(path, surface, alpha);
        fill(path, hasGap ? gap : hasWindow ? fail : color, alpha);
      } else if (hasWindow && hasGap) fill(path, gap, .48);
      const lower = heights.lowerBound(file);
      if (lower) ctx.setLineDash([3, 2]);
      if (hasWindow || hasGap) stroke(path, hasWindow ? fail : gap, 1.5, 1);
      else stroke(path, value == null ? line : ink, .8, alpha * .45);
      if (!dim && (links || file === selected)) anchors.set(file, project(tower, top));
      if (lower) ctx.setLineDash([]);
      if (!dim) hits.push({ path: outline, file });
    }
    const anchor = rim.reduce((a, b) => a.x < b.x ? a : b);
    const compact = spacing * rise * scale < 40;
    const y = project(origin).y + (compact ? 4 : -12);
    if (!rail || anchor.x < rail || y < 16 || y > h - (compact ? 6 : 24) ||
        Math.abs(y - lastLabel) < (compact ? 16 : 38)) continue;
    lastLabel = y;
    stroke(polygon([{ x: rail - 10, y }, anchor]), line, 1, .75);
    ctx.globalAlpha = 1;
    ctx.fillStyle = towers.some(tower => tower.file === selected) ? token("accent-text") : ink;
    ctx.font = `600 14px ${token("font-sans")}`;
    const short = name.length > 21 ? `…${name.slice(-20)}` : name;
    ctx.fillText(compact ? `${short} · ${towers.length}` : short, 12, y, rail - 26);
    if (compact) continue;
    ctx.font = `12px ${token("font-mono")}`;
    ctx.fillStyle = muted;
    const unit = groups.every(group => group.component) ? "owner" : "group";
    const prefix = groups.length > 1 ? `${groups.length} ${unit}s · ` : "";
    ctx.fillText(`${prefix}${towers.length} module${towers.length === 1 ? "" : "s"}`, 12, y + 20, rail - 20);
  }
  const center = selected && anchors.get(selected);
  if (center && links) {
    const incoming = new Set(links.incoming.map(link => link.file));
    for (const direction of [links.incoming, links.outgoing]) {
      for (const { file } of direction) {
        const end = anchors.get(file);
        if (!end) continue;
        if (direction === links.outgoing && incoming.has(file)) ctx.setLineDash([5, 5]);
        if (direction === links.incoming) connection(end, center, teal, 2, .9);
        else connection(center, end, copper, 2, .9);
        ctx.setLineDash([]);
        const dot = new Path2D();
        dot.arc(end.x, end.y, 3, 0, Math.PI * 2);
        stroke(dot, ink, 1.5, 1);
      }
    }
  }
  if (center) {
    const ring = new Path2D();
    ring.arc(center.x, center.y, 8, 0, Math.PI * 2);
    stroke(ring, surface, 6, 1);
    stroke(ring, ink, 3, 1);
    for (const hit of hits) if (hit.file === selected) stroke(hit.path, ink, 2, 1);
  }
  return { hits, center };
}

export function CodeStrata(props: Props) {
  const { owners, data, select, neighborhood } = props;
  const district = props.district ? props.focus : undefined;
  const model = useMemo(() => layout(owners, data, neighborhood, district), [owners, data, neighborhood, district]);
  const ref = useRef<HTMLCanvasElement>(null);
  const view = useRef(district ? { ...initial, angle: .62, tilt: .72 } :
    model.halfWidth > 400 ? { ...initial, angle: .14, tilt: .17 } : { ...initial });
  const hover = useRef<HTMLOutputElement>(null);
  const previous = useRef(props.selected);
  useLayoutEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    let hits: Hit[] = [];
    function at(event: MouseEvent) {
      return hits.find(({ path }) => ctx?.isPointInPath(path,
        event.offsetX * devicePixelRatio, event.offsetY * devicePixelRatio))?.file;
    }
    function preview(file?: AtlasModule) {
      if (!hover.current) return;
      const value = file && props.scale.value(file);
      hover.current.textContent = file ? `${file.path} · ${props.scale.lowerBound(file) ? "≥" : ""}${value ?? "—"} ${props.scale.metric}` : "";
    }
    let frame = 0;
    const fade = previous.current !== props.selected && (props.connections || neighborhood) &&
      !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const start = performance.now();
    const paint = () => {
      const ratio = devicePixelRatio;
      const width = Math.round(canvas.clientWidth * ratio);
      const height = Math.round(canvas.clientHeight * ratio);
      if (width !== canvas.width || height !== canvas.height) {
        canvas.width = width;
        canvas.height = height;
      }
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      const camera = view.current;
      const reveal = fade ? Math.min(1, (performance.now() - start) / 280) : 1;
      const scene = draw(ctx, model, camera, props, reveal);
      const center = scene.center;
      const changed = previous.current !== props.selected;
      previous.current = props.selected;
      if (changed && center && (center.x < 12 || center.y < 12 ||
          center.x > canvas.clientWidth - 12 || center.y > canvas.clientHeight - 12)) {
        view.current = { ...camera, x: camera.x + canvas.clientWidth / 2 - center.x,
          y: camera.y + canvas.clientHeight / 2 - center.y };
        hits = draw(ctx, model, view.current, props, reveal).hits.reverse();
      } else hits = scene.hits.reverse();
      if (reveal < 1) schedule();
    };
    const schedule = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(paint);
    };
    const resize = new ResizeObserver(paint);
    resize.observe(canvas);
    const theme = new MutationObserver(schedule);
    const shell = canvas.closest("[data-theme]");
    if (shell) theme.observe(shell, { attributeFilter: ["data-theme"] });
    let drag: { start: Point; view: typeof initial; pan: boolean; moved: boolean } | undefined;
    canvas.onpointerdown = event => {
      if (!event.isPrimary || event.button !== 0) return;
      canvas.setPointerCapture(event.pointerId);
      drag = { start: { x: event.clientX, y: event.clientY }, view: view.current, pan: event.shiftKey, moved: false };
    };
    canvas.onpointermove = event => {
      if (!event.isPrimary) return;
      if (!drag) { preview(at(event)); return; }
      preview();
      const dx = event.clientX - drag.start.x, dy = event.clientY - drag.start.y;
      if (!drag.moved && Math.hypot(dx, dy) < 4) return;
      drag.moved = true;
      view.current = drag.pan ? { ...drag.view, x: drag.view.x + dx, y: drag.view.y + dy } :
        { ...drag.view, angle: drag.view.angle + dx * .008,
          tilt: Math.min(1.35, Math.max(.17, drag.view.tilt + dy * .006)) };
      schedule();
    };
    canvas.onpointerup = event => {
      if (!drag || !event.isPrimary) return;
      if (!drag.moved) {
        const file = at(event);
        if (file) select(file);
      }
      drag = undefined;
    };
    canvas.onlostpointercapture = () => { drag = undefined; };
    const focus = (event: MouseEvent) => {
      const file = at(event);
      if (file) props.focusImports?.(file);
    };
    canvas.addEventListener("dblclick", focus);
    canvas.onwheel = event => {
      event.preventDefault();
      const camera = view.current;
      const zoom = Math.max(.45, Math.min(8, camera.zoom * Math.exp(-event.deltaY * .0015)));
      const factor = zoom / camera.zoom;
      const center = (canvas.clientWidth + labelWidth(canvas.clientWidth, props.labels && !props.district)) / 2;
      view.current = { ...camera, zoom,
        x: camera.x + (event.offsetX - center - camera.x) * (1 - factor),
        y: camera.y + (event.offsetY - canvas.clientHeight / 2 - camera.y) * (1 - factor) };
      schedule();
    };
    return () => {
      preview();
      resize.disconnect();
      theme.disconnect();
      canvas.removeEventListener("dblclick", focus);
      cancelAnimationFrame(frame);
      canvas.onpointerdown = canvas.onpointermove = canvas.onpointerup = canvas.onlostpointercapture = canvas.onwheel = null;
    };
  }, [model, props, select]);
  return <>
    <small>{model.structural && "Structural tiers by owner size · "}
      Drag to orbit · Scroll to zoom · Shift + drag to pan · Click to inspect
      {props.focusImports && " · Double-click to center direct imports"}</small>
    <canvas ref={ref} onPointerLeave={() => { if (hover.current) hover.current.textContent = ""; }}
      aria-label="Module buildings by deck. Select modules in the Atlas inspector." />
    <output className="atlas-hover" ref={hover} />
  </>;
}
