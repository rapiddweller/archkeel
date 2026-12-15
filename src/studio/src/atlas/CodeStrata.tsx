import { useLayoutEffect, useMemo, useRef } from "react";
import type { AtlasData, AtlasModule } from "../api/studio-api.js";
import { groupRoutes, type Group, type TowerScale } from "./chart.js";

interface Props {
  data: AtlasData;
  owners: Group[];
  focus: Group;
  scale: TowerScale;
  selected?: AtlasModule;
  select(file: AtlasModule): void;
  labels: boolean;
  attention: boolean;
}

interface Point { x: number; y: number }
interface Site extends Point { deck: number }
interface Tower extends Site { file: AtlasModule; radius: number }
interface Hit { file: AtlasModule; path: Path2D }

function layout(owners: Group[], data: AtlasData) {
  const components = new Map(data.components.map(c => [c.id, c]));
  const buckets = new Map<string, { name: string; groups: Group[] }>();
  const batch = Math.ceil(owners.length / 3);
  let structural = false;
  owners.forEach((owner, i) => {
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
  const halfWidth = Math.max(400, buckets.size * 90);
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
      group.files.forEach((file, j) => towers.push({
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

function draw(ctx: CanvasRenderingContext2D, model: ReturnType<typeof layout>, view: typeof initial,
  { labels, attention, selected, focus, data, scale: heights }: Props) {
  const { canvas } = ctx;
  const style = getComputedStyle(canvas);
  const token = (name: string) => style.getPropertyValue(`--${name}`).trim();
  const ink = token("ink"), muted = token("ink-muted"), surface = token("surface-0");
  const teal = token("pass"), copper = token("accent"), line = token("line-strong");
  const fail = token("fail"), gap = token("unknown");
  const { clientWidth: w, clientHeight: h } = canvas;
  const { decks, routes, halfWidth } = model;
  const rail = labelWidth(w, labels);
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
  for (const { from, to, route } of routes) {
    const a = project(from), b = project(to);
    const path = new Path2D();
    path.moveTo(a.x, a.y);
    const mid = (a.y + b.y) / 2 + from.x * .06 * scale;
    path.lineTo(a.x, mid);
    path.lineTo(b.x, mid);
    path.lineTo(b.x, b.y);
    const active = focus.id === route.source || focus.id === route.target;
    const undecided = data.total_violations !== null && "undecided" in route && route.undecided > 0;
    const color = undecided ? gap : teal;
    const opacity = attention && !undecided ? .08 : active || undecided ? .95 : .52;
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
      const color = hasWindow ? fail : hasGap ? gap : teal;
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
        fill(side, color, alpha * (i % 2 ? .29 : .56));
        stroke(side, color, .8, alpha * .84);
      }
      if (value != null) {
        fill(path, surface, alpha);
        fill(path, hasGap ? gap : color, alpha * (hasWindow || hasGap ? 1 : .82));
      } else if (hasWindow && hasGap) fill(path, gap, .48);
      const lower = heights.lowerBound(file);
      if (lower) ctx.setLineDash([3, 2]);
      if (hasWindow || hasGap) stroke(path, color, 1.5, 1);
      else stroke(path, value == null ? line : ink, .8, alpha * .65);
      if (!dim && file === selected) stroke(outline, copper, 2.5, 1);
      if (lower) ctx.setLineDash([]);
      if (!dim) hits.push({ path: outline, file });
    }
    const anchor = rim.reduce((a, b) => a.x < b.x ? a : b);
    const y = project(origin).y - 12;
    if (!rail || anchor.x < rail || y < 16 || y > h - 24 || Math.abs(y - lastLabel) < 38) continue;
    lastLabel = y;
    stroke(polygon([{ x: rail - 10, y }, anchor]), line, 1, .75);
    ctx.globalAlpha = 1;
    ctx.fillStyle = towers.some(tower => tower.file === selected) ? token("accent-text") : ink;
    ctx.font = `600 14px ${token("font-sans")}`;
    ctx.fillText(name, 12, y, rail - 26);
    ctx.font = `12px ${token("font-mono")}`;
    ctx.fillStyle = muted;
    const unit = groups.every(group => group.component) ? "owner" : "group";
    ctx.fillText(`${groups.length} ${unit}${groups.length === 1 ? "" : "s"} · ${towers.length} module${towers.length === 1 ? "" : "s"}`, 12, y + 20, rail - 20);
  }
  return hits;
}

export function CodeStrata(props: Props) {
  const { owners, data, select } = props;
  const model = useMemo(() => layout(owners, data), [owners, data]);
  const ref = useRef<HTMLCanvasElement>(null);
  const view = useRef(model.halfWidth > 400 ? { ...initial, angle: .14, tilt: .17 } : { ...initial });
  useLayoutEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const camera = view.current;
    let hits: Hit[] = [];
    let frame = 0;
    const paint = () => {
      const ratio = devicePixelRatio;
      const width = Math.round(canvas.clientWidth * ratio);
      const height = Math.round(canvas.clientHeight * ratio);
      if (width !== canvas.width || height !== canvas.height) {
        canvas.width = width;
        canvas.height = height;
      }
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      hits = draw(ctx, model, camera, props).reverse();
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
      drag = { start: { x: event.clientX, y: event.clientY }, view: { ...camera }, pan: event.shiftKey, moved: false };
    };
    canvas.onpointermove = event => {
      if (!drag || !event.isPrimary) return;
      const dx = event.clientX - drag.start.x, dy = event.clientY - drag.start.y;
      if (!drag.moved && Math.hypot(dx, dy) < 4) return;
      drag.moved = true;
      if (drag.pan) {
        camera.x = drag.view.x + dx;
        camera.y = drag.view.y + dy;
      } else {
        camera.angle = drag.view.angle + dx * .008;
        camera.tilt = Math.min(1.35, Math.max(.08, drag.view.tilt + dy * .006));
      }
      schedule();
    };
    canvas.onpointerup = event => {
      if (!drag || !event.isPrimary) return;
      if (!drag.moved) {
        const hit = hits.find(({ path }) => ctx.isPointInPath(path,
          event.offsetX * devicePixelRatio, event.offsetY * devicePixelRatio));
        if (hit) select(hit.file);
      }
      drag = undefined;
    };
    canvas.onlostpointercapture = () => { drag = undefined; };
    canvas.onwheel = event => {
      event.preventDefault();
      const zoom = Math.max(.45, Math.min(8, camera.zoom * Math.exp(-event.deltaY * .0015)));
      const factor = zoom / camera.zoom;
      const center = (canvas.clientWidth + labelWidth(canvas.clientWidth, props.labels)) / 2;
      camera.x += (event.offsetX - center - camera.x) * (1 - factor);
      camera.y += (event.offsetY - canvas.clientHeight / 2 - camera.y) * (1 - factor);
      camera.zoom = zoom;
      schedule();
    };
    return () => {
      resize.disconnect();
      theme.disconnect();
      cancelAnimationFrame(frame);
      canvas.onpointerdown = canvas.onpointermove = canvas.onpointerup = canvas.onlostpointercapture = canvas.onwheel = null;
    };
  }, [model, props, select]);
  return <>
    <small>{model.structural && "Structural tiers by owner size · "}
      Drag to orbit · Scroll to zoom · Shift + drag to pan · Click to inspect</small>
    <canvas ref={ref} aria-label="Module buildings by deck. Select modules in the Atlas inspector." />
  </>;
}
