import { useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { BrokenPath } from "../inspector/BrokenPath.js";
import {
  observed, proofMark, routeStyle, serviceName, serviceStyle, storyDirection, stepName, stepProof, systemLabel, transitionLabel,
} from "./proof.js";
import type { CheckedStory, StoryStep } from "../model/story-model.js";
import type { Story } from "./use-story.js";

const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const unknownLane = "Owner unknown";

function ServiceIcon({ system }: { system: string }) {
  const icon = () => {
    switch (system) {
      case "postgres":
      case "postgresql":
        return <g fill="#356790" stroke="#e1f4ff" strokeWidth="1.25" strokeLinejoin="round">
          <path d="M15 5C7 1 1 4 3 12l3 10q2 4 6-3h8q4 6 6 2l3-12Q29 1 18 5Z" />
          <path d="M10 15C5 4 22 1 23 12l-3 6q3 3 8 2-1 3-8 3l-1 4q-3 5-5 0v-7q-3 4-6 2l4-4Z" />
          <path d="M12 12h2m4 0h2m-6 8 1-4" fill="none" strokeLinecap="round" />
        </g>;
      case "redis":
        return <g stroke="#ffb5a0" strokeWidth=".8" strokeLinejoin="round">
          {[13, 8, 3].map(y => <path key={y} fill={y === 3 ? "#eb4237" : "#b52324"}
            d={`M2 ${y + 6}l14-6 14 6v3l-14 6-14-6z`} />)}
          <path fill="white" d="m8 9 4-2 4 2-4 2zm9-1 5-1-2 4z" />
        </g>;
      case "mongodb":
        return <g><path fill="#42b66b" d="M16 1C13 7 6 11 10 21l6 8 6-8C25 12 20 7 16 1Z" />
          <path fill="#197844" d="M16 1v28l6-8C25 12 20 7 16 1Z" />
          <path stroke="#a3d496" d="M16 12v19" /></g>;
      case "sqlite":
      case "relational_database":
        return <g stroke="currentColor" strokeWidth="2" fill="none">
          <ellipse cx="16" cy="7" rx="11" ry="4" />
          <path d="M5 7v17c0 6 22 6 22 0V7M5 15c0 6 22 6 22 0" />
        </g>;
      default:
        return <g stroke="currentColor" strokeWidth="2" fill="none">
          <path d="m16 2 12 7v14l-12 7-12-7V9Zm0 28V16L4 9m12 7 12-7" />
        </g>;
    }
  };
  return <svg viewBox="0 0 32 32" width="30" height="30" aria-hidden="true">{icon()}</svg>;
}

interface Route {
  d: string;
  style: string;
  current: boolean;
  label?: { x: number; y: number; text: string };
}

function measureRoutes(timeline: HTMLElement, steps: readonly StoryStep[], index: number, overview: boolean, drawing: boolean) {
  const frame = timeline.getBoundingClientRect();
  const scale = frame.width / timeline.offsetWidth || 1;
  function place(node: Element) {
    const rect = node.getBoundingClientRect();
    const left = (rect.left - frame.left) / scale, top = (rect.top - frame.top) / scale;
    const width = rect.width / scale, height = rect.height / scale;
    return { left, top, right: left + width, bottom: top + height, x: left + width / 2, y: top + height / 2 };
  }
  const routes: Route[] = [], external: Route[] = [];
  const nodes = [...timeline.querySelectorAll(".story-node")].slice(0, overview ? steps.length : index + (drawing ? 2 : 1));
  const positions = nodes.map(place);
  nodes.forEach((node, position) => {
    const next = positions[position], step = steps[position];
    const services = step.external?.length ? node.nextElementSibling : null;
    const cards = services?.querySelectorAll(".story-external-card");
    if (overview || position <= index) step.external?.forEach((system, item) => {
      const card = cards?.item(item);
      if (!card) return;
      const to = place(card), style = serviceStyle(system);
      const mid = (next.right + to.left) / 2;
      const reverse = style === "observed" && system.direction === "reads";
      const d = reverse
        ? `M${to.left} ${to.y} C${mid} ${to.y} ${mid} ${next.y} ${next.right} ${next.y}`
        : `M${next.right} ${next.y} C${mid} ${next.y} ${mid} ${to.y} ${to.left} ${to.y}`;
      external.push({ d, style: style === "observed" && system.direction === "reads_writes" ? "observed both" : style,
        current: position === index });
    });
    if (!position) return;
    const previous = positions[position - 1];
    const turn = (services ? Math.min(next.top, place(services).top) : next.top) - 18;
    const sign = Math.sign(next.x - previous.x);
    const d = sign === 0 ? `M${next.x} ${previous.bottom} V${next.top}`
      : `M${previous.x} ${previous.bottom} V${turn - 8} q0 8 ${sign * 8} 8 H${next.x - sign * 8} q${sign * 8} 0 ${sign * 8} 8 V${next.top}`;
    const text = transitionLabel(step.transition);
    routes.push({
      d, style: routeStyle(step), current: position === index,
      label: text ? { x: (previous.x + next.x) / 2, y: turn + 3, text } : undefined,
    });
  });
  return { flight: drawing ? routes.pop() : undefined, routes, external };
}

interface Motion {
  motion: Story["motion"];
  onArrival(): void;
  viewport: RefObject<HTMLElement | null>;
  details: RefObject<HTMLElement | null>;
}

// The mask and the arrowhead share a distance along the measured path. A mask keeps
// the original dash pattern intact, including on an interpreted or unknown link.
function Flight({ route, motion, onArrival, viewport, details }: Motion & { route: Route }) {
  const mask = useRef<SVGPathElement>(null);
  const tip = useRef<SVGPolygonElement>(null);
  const elapsed = useRef(0);

  useLayoutEffect(() => {
    const path = mask.current, arrow = tip.current, view = viewport.current;
    const svg = path?.ownerSVGElement;
    if (!path || !arrow || !view || !svg) return;
    const length = path.getTotalLength();
    const duration = reducedMotion() ? 0 : 2300;
    const start = performance.now() - elapsed.current;
    const frame = view.getBoundingClientRect();
    const panel = details.current?.getBoundingClientRect();
    const bottom = panel && panel.left < frame.right && panel.right > frame.left ? panel.top : frame.bottom;
    const width = view.clientWidth, height = bottom - frame.top;
    const margin = Math.min(90, width / 4);
    const header = svg.parentElement?.previousElementSibling?.clientHeight ?? 0;
    let request = 0;
    const draw = (now: number) => {
      if (motion === "moving") elapsed.current = Math.max(0, now - start);
      const time = duration ? Math.min(1, elapsed.current / duration) : 1;
      const progress = time * time * (3 - 2 * time);
      const distance = progress * length;
      const point = path.getPointAtLength(distance);
      const before = path.getPointAtLength(Math.max(0, distance - 1));
      const angle = Math.atan2(point.y - before.y, point.x - before.x) * 180 / Math.PI;
      // Follow the tip only when it leaves the visible area. The board may still
      // be moving from the centered opening position.
      const bounds = svg.getBoundingClientRect();
      const x = bounds.left - frame.left + point.x, y = bounds.top - frame.top + point.y;
      path.setAttribute("stroke-dashoffset", String(1 - progress));
      arrow.setAttribute("transform", `translate(${point.x} ${point.y}) rotate(${angle})`);
      if (motion !== "moving") return;
      const dx = x - Math.min(width - margin, Math.max(margin, x));
      const dy = height > header + 80 ? y - Math.min(height - 40, Math.max(header + 40, y)) : 0;
      if (Math.abs(dx) >= .5 || Math.abs(dy) >= .5) view.scrollBy(dx, dy);
      if (time === 1) onArrival();
      else request = requestAnimationFrame(draw);
    };
    draw(performance.now());
    return () => cancelAnimationFrame(request);
  }, [route.d, motion, viewport, details, onArrival]);

  return <g className={`story-flight ${route.style}`}>
    <mask id="story-reveal" maskUnits="userSpaceOnUse" x="0" y="0" width="100%" height="100%">
      <path ref={mask} d={route.d} fill="none" stroke="white" strokeWidth="10"
        pathLength="1" strokeDasharray="1" strokeDashoffset="1" />
    </mask>
    <path d={route.d} mask="url(#story-reveal)" />
    <polygon ref={tip} points="0,0 -15,-7 -11,0 -15,7" fill="currentColor" />
  </g>;
}

function Routes({ routes, external = false, children }: { routes: Route[]; external?: boolean; children?: React.ReactNode }) {
  const id = external ? "service-arrow" : "story-arrow";
  return <svg className={external ? "story-external-routes" : "story-routes"} aria-hidden="true">
    <defs>
      <marker id={id} viewBox="0 0 10 10" markerWidth="5" markerHeight="5" refX="9" refY="5" orient="auto-start-reverse">
        <polygon points="0,0 10,5 0,10" fill="context-stroke" />
      </marker>
    </defs>
    {routes.map(({ d, style, current, label }, position) => {
      const arrow = !external || style.startsWith("observed") ? `url(#${id})` : undefined;
      return <g key={position} className={style + (current ? " now" : "")}>
        <path d={d} markerEnd={arrow} markerStart={style === "observed both" ? arrow : undefined} />
        {label && <text x={label.x} y={label.y} textAnchor="middle" className="story-route-label">{label.text}</text>}
      </g>;
    })}
    {children}
  </svg>;
}

export function StoryBoard({ story, index, onGo, viewport, details, overview, motion, onArrival, presenting }: Motion & {
  story: CheckedStory;
  index: number;
  onGo(index: number): void;
  overview: boolean;
  presenting: boolean;
}) {
  const { steps, chapters } = story;
  const timeline = useRef<HTMLDivElement>(null);
  const [paint, setPaint] = useState<ReturnType<typeof measureRoutes>>({ routes: [], external: [], flight: undefined });
  const drawing = motion !== null;
  const opening = !presenting && !overview && !drawing && index === 0 && !steps[0].external?.length && !steps[0].chapter;
  const lanes = new Map<string, number>();
  for (const step of steps) {
    const lane = step.lane ?? unknownLane;
    if (!lanes.has(lane)) lanes.set(lane, lanes.size + 1);
  }
  const services = steps.some(step => step.external?.length);
  const visible = overview ? steps : steps.slice(0, index + 1);
  const visibleLanes = new Set(visible.map(step => step.lane ?? unknownLane));
  if (drawing) visibleLanes.add(steps[index + 1].lane ?? unknownLane);
  const activeLane = steps[index].lane ?? unknownLane;
  const chapterTitles = new Map(chapters.map(({ id, title }) => [id, title]));

  useLayoutEffect(() => {
    const grid = timeline.current;
    if (!grid) return;
    const redraw = () => setPaint(measureRoutes(grid, steps, index, overview, drawing));
    const observer = new ResizeObserver(redraw);
    observer.observe(grid);
    redraw();
    return () => observer.disconnect();
  }, [steps, index, overview, drawing, presenting]);

  useLayoutEffect(() => {
    const view = viewport.current;
    if (!view || drawing) return;
    function center(view: HTMLElement) {
      if (opening) {
        view.scrollTo(0, 0);
        return;
      }
      const active = timeline.current?.querySelector("[aria-current='step']")?.getBoundingClientRect();
      if (!active) return;
      const frame = view.getBoundingClientRect();
      const panel = details.current?.getBoundingClientRect();
      const overlaps = panel && panel.left < frame.right && panel.right > frame.left && panel.top < frame.bottom;
      const height = overlaps ? panel.top - frame.top : frame.height;
      const target = timeline.current?.querySelector(".story-external-card.active")?.getBoundingClientRect();
      const width = target && target.right - active.left <= frame.width ? target.right - active.left : active.width;
      const header = timeline.current?.previousElementSibling?.clientHeight ?? 0;
      const previous = presenting && index > 0
        ? timeline.current?.querySelectorAll(".story-node")[index - 1].getBoundingClientRect() : null;
      const top = previous && active.bottom - previous.top < height - header ? previous.top : active.top;
      const pair = previous && !target && Math.abs(previous.x - active.x) + width < frame.width;
      const centerX = pair ? (previous.x + active.x + width) / 2 : active.x + width / 2;
      view.scrollTo({
        top: view.scrollTop + (top + active.bottom - height - header) / 2 - frame.top,
        left: view.scrollLeft + centerX - frame.left - frame.width / 2,
        behavior: reducedMotion() ? "auto" : "smooth",
      });
    }
    center(view);
    const observer = new ResizeObserver(() => center(view));
    observer.observe(view);
    if (details.current) observer.observe(details.current);
    return () => observer.disconnect();
  }, [steps, index, viewport, details, drawing, opening, presenting]);

  let row = 1, railEnd = 1;
  let chapter: string | undefined;
  const entries = steps.flatMap((step, position) => {
    const parts = [];
    const visibility = position > index && !overview ? "hidden" : undefined;
    if (!presenting && step.chapter && step.chapter !== chapter) {
      chapter = step.chapter;
      parts.push(<h3 key={`chapter:${position}`} className="story-chapter" style={{ gridRow: row++, visibility }}>
        {chapterTitles.get(chapter) ?? chapter}
      </h3>);
    }
    const narration = step.title ?? step.note;
    const site = step.defined_at;
    const file = site?.path ? site.path.split("/").at(-1) + (site.line ? ":" + site.line : "") : null;
    const style: CSSProperties = { gridColumn: lanes.get(step.lane ?? unknownLane), gridRow: row, visibility };
    const status = stepProof(step, position);
    const [mark, markName] = proofMark(status);
    parts.push(<button key={`step:${position}`} type="button" className="story-node" style={style}
      aria-current={position === index ? "step" : undefined} onClick={() => onGo(position)}>
      <span className="story-step-head"><span>{position + 1}</span><strong>{stepName(step)}</strong></span>
      {file && <span className="story-step-title" title={file}><BrokenPath text={file} /></span>}
      {narration && <span className="story-narration" title={`Author · ${narration}`}>{narration}</span>}
      <span className={`story-proof ${status}`}>{mark} {markName}</span>
      {step.external?.filter(observed).map((system, item) => <span key={item} className="story-system">
        {systemLabel(system)}
      </span>)}
    </button>);
    if (step.external?.length) parts.push(<aside key={`services:${position}`} className="story-external-rail"
      aria-label={`External systems at step ${position + 1}`} style={{ gridColumn: lanes.size + 1, gridRow: row, visibility }}>
      {step.external.map((system, item) => <button key={item} type="button" onClick={() => onGo(position)}
        className={`story-external-card ${serviceStyle(system)}${position === index ? " active" : ""}`}
        data-system={system.system}>
        <ServiceIcon system={system.system} />
        <span><b>{serviceName(system)}</b>
          <span className="story-external-label">{storyDirection(system)}</span>
          {observed(system) && system.binding !== "external" && <span>Binding unknown</span>}
        </span>
      </button>)}
    </aside>);
    row++;
    if (overview || position <= index + Number(drawing)) railEnd = row;
    return parts;
  });

  return <section className={`story-board${opening ? " opening" : ""}${services ? " with-services" : ""}${overview ? " overview" : ""}`} aria-label="Story lanes"
    data-motion={motion} style={{ "--story-lanes": lanes.size } as CSSProperties}>
    <div className="story-lane-headings">
      {[...lanes.keys()].map(lane => <strong key={lane} className={lane === activeLane ? "active" : undefined} title={lane} style={{ visibility: visibleLanes.has(lane) ? undefined : "hidden" }}>
        <BrokenPath text={lane} />
      </strong>)}
      {services && <span style={{ visibility: visible.some(step => step.external?.length) ? undefined : "hidden" }}>External systems</span>}
    </div>
    <div className="story-timeline" ref={timeline}>
      {[...lanes].map(([lane, column]) => visibleLanes.has(lane) && <div key={lane} className={lane === activeLane ? "story-rail active" : "story-rail"}
        style={{ gridColumn: column, gridRow: `1 / ${railEnd}` }} />)}
      <Routes routes={paint.routes}>
        {motion && paint.flight && <Flight route={paint.flight} motion={motion} onArrival={onArrival}
          viewport={viewport} details={details} />}
      </Routes>
      {services && <Routes routes={paint.external} external />}
      {entries}
    </div>
  </section>;
}
