import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { BrokenPath } from "../inspector/BrokenPath.js";
import {
  observedSystems, proofClass, proofMark, storyDirection, stepName, systemIcon, systemLabel, transitionLabel,
} from "./proof.js";
import type { CheckedStory, StoryStep } from "../model/story-model.js";

const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const unknownLane = "Owner unknown";

interface Route {
  d: string;
  status: string;
  current: boolean;
  end: { x: number; y: number };
  label: { x: number; y: number; text: string } | null;
}

interface ExternalRoute {
  d: string;
  reversePath: string | null;
  end: { x: number; y: number };
  label: { x: number; y: number; text: string };
  className: string;
  animate: boolean;
}

interface Paint {
  routes: readonly Route[];
  external: ExternalRoute | null;
  scrolls: boolean;
}

const noPaint: Paint = { routes: [], external: null, scrolls: false };

// The position of a node in the timeline, in the unscaled units of its frame.
function place(node: Element, frame: DOMRect, scale: number) {
  const rect = node.getBoundingClientRect();
  return {
    left: (rect.left - frame.left) / scale, right: (rect.right - frame.left) / scale,
    top: (rect.top - frame.top) / scale, bottom: (rect.bottom - frame.top) / scale,
  };
}

function measureRoutes(timeline: HTMLElement, steps: readonly StoryStep[], index: number): Route[] {
  const frame = timeline.getBoundingClientRect();
  const scale = frame.width / timeline.offsetWidth || 1;
  const positions = [...timeline.querySelectorAll(".story-node")].map(node => place(node, frame, scale));
  const routes: Route[] = [];
  positions.forEach((next, position) => {
    if (!position || position > index) return;
    const status = steps[position].status;
    const previous = positions[position - 1];
    const x = (previous.left + previous.right) / 2;
    const mid = (next.top + next.bottom) / 2;
    const direction = Math.sign(next.left - previous.left);
    const endX = direction === 0 ? x : direction > 0 ? next.left : next.right;
    const endY = direction === 0 ? next.top : mid;
    const d = direction === 0
      ? `M${x} ${previous.bottom} V${endY}`
      : `M${x} ${previous.bottom} V${mid - 10} Q${x} ${mid} ${x + direction * 10} ${mid} H${endX}`;
    const text = transitionLabel(steps[position].transition);
    routes.push({
      d, status, current: position === index, end: { x: endX, y: endY },
      label: text ? { x: (x + endX) / 2, y: direction === 0 ? (previous.bottom + endY) / 2 : mid - 4, text } : null,
    });
  });
  return routes;
}

function measureExternal(stage: HTMLElement, step: StoryStep): ExternalRoute | null {
  const node = stage.querySelector(".story-node[aria-current='step']");
  const card = stage.querySelector<HTMLElement>(".story-external-card.active");
  if (!node || !card) return null;
  const target = observedSystems(step).find(system => system.system === card.dataset.system);
  if (!target) return null;
  const frame = stage.getBoundingClientRect();
  const from = node.getBoundingClientRect();
  const to = card.getBoundingClientRect();
  const scale = frame.width / stage.offsetWidth || 1;
  const x1 = (from.right - frame.left) / scale, y1 = (from.top + from.height / 2 - frame.top) / scale;
  const x2 = (to.left - frame.left) / scale, y2 = (to.top + to.height / 2 - frame.top) / scale;
  const middle = (x1 + x2) / 2;
  const reverse = target.direction === "reads" && Boolean(target.direction_evidence?.length);
  const forward = `M${x1} ${y1} H${middle} V${y2} H${x2}`;
  const backward = `M${x2} ${y2} H${middle} V${y1} H${x1}`;
  const known = storyDirection(target) !== "Direction unknown";
  return {
    d: reverse ? backward : forward,
    reversePath: target.direction === "reads_writes" ? backward : null,
    end: reverse ? { x: x1, y: y1 } : { x: x2, y: y2 },
    label: { x: middle + 4, y: (y1 + y2) / 2, text: storyDirection(target) },
    className: target.binding === "unknown" || !known ? "unknown" : "observed",
    animate: known && !reducedMotion(),
  };
}

function samePaint(a: Paint, b: Paint) {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function StoryBoard({ story, index, onGo, viewport, details }: {
  story: CheckedStory;
  index: number;
  onGo(index: number): void;
  viewport: RefObject<HTMLElement | null>;
  details: RefObject<HTMLElement | null>;
}) {
  const { steps, chapters } = story;
  const stage = useRef<HTMLDivElement>(null);
  const timeline = useRef<HTMLDivElement>(null);
  const [paint, setPaint] = useState(noPaint);
  const [resized, setResized] = useState(0);
  const lanes = [...new Set(steps.map(step => step.lane ?? unknownLane))];
  const activeLane = steps[index].lane ?? unknownLane;
  const chapterTitles = new Map(chapters.map(({ id, title }) => [id, title]));
  const motion = !reducedMotion();

  useLayoutEffect(() => {
    if (!stage.current || !timeline.current || !viewport.current) return;
    const next: Paint = {
      routes: measureRoutes(timeline.current, steps, index),
      external: measureExternal(stage.current, steps[index]),
      scrolls: viewport.current.scrollWidth > viewport.current.clientWidth,
    };
    setPaint(previous => samePaint(previous, next) ? previous : next);
  }, [steps, index, resized, viewport]);

  useEffect(() => {
    const frame = stage.current?.parentElement;
    if (!frame) return;
    const observer = new ResizeObserver(() => setResized(count => count + 1));
    observer.observe(frame);
    return () => observer.disconnect();
  }, []);

  // Keep the active step in view, above the details panel when the panel covers the page.
  useEffect(() => {
    const view = viewport.current;
    const active = timeline.current?.querySelector("[aria-current='step']")?.getBoundingClientRect();
    if (!view || !active) return;
    const frame = view.getBoundingClientRect();
    const panel = details.current?.getBoundingClientRect();
    const overlaps = panel !== undefined && panel.left < frame.right && panel.right > frame.left && panel.top < frame.bottom;
    const visibleHeight = panel !== undefined && overlaps ? Math.max(0, panel.top - frame.top) : frame.height;
    const target = stage.current?.querySelector(".story-external-card.active")?.getBoundingClientRect();
    const bothFit = target !== undefined && Math.max(active.right, target.right) - Math.min(active.left, target.left) <= frame.width;
    const focusLeft = bothFit ? Math.min(active.left, target.left) : active.left;
    const focusWidth = bothFit ? Math.max(active.right, target.right) - focusLeft : active.width;
    view.scrollTo({
      top: view.scrollTop + active.top - frame.top - (visibleHeight - active.height) / 2,
      left: view.scrollLeft + focusLeft - frame.left - (frame.width - focusWidth) / 2,
      behavior: reducedMotion() ? "auto" : "smooth",
    });
  }, [steps, index, viewport, details]);

  const systems = new Map<string, ReturnType<typeof observedSystems>[number]>();
  for (const step of steps) for (const system of observedSystems(step)) systems.set(system.system, system);
  const current = observedSystems(steps[index]);

  let row = 1;
  let chapter: string | undefined;
  const entries = steps.flatMap((step, position) => {
    const parts = [];
    if (step.chapter && step.chapter !== chapter) {
      chapter = step.chapter;
      parts.push(<h3 key={`chapter:${position}`} className="story-chapter"
        style={{ gridRow: row++, visibility: position > index ? "hidden" : undefined }}>
        {chapterTitles.get(chapter) ?? chapter}
      </h3>);
    }
    const site = step.defined_at;
    const style: CSSProperties = {
      gridColumn: lanes.indexOf(step.lane ?? unknownLane) + 1, gridRow: row++,
      visibility: position > index ? "hidden" : undefined,
    };
    const [mark, markName] = proofMark(step.status);
    parts.push(<button key={`step:${position}`} type="button" className="story-node" style={style}
      aria-current={position === index ? "step" : undefined} onClick={() => onGo(position)}>
      <strong>{stepName(step)}</strong>
      {site?.path && <span className="story-step-title" title={`${site.path.split("/").at(-1)}${site.line ? ":" + site.line : ""}`}>
        <BrokenPath text={`${site.path.split("/").at(-1)}${site.line ? ":" + site.line : ""}`} />
      </span>}
      {step.note && <span className="story-narration">{step.note}</span>}
      {observedSystems(step).map(system => <span key={system.system}
        className={`story-system${system.binding === "unknown" ? " unknown" : ""}`}
        title={system.reason ?? "Static call and import; runtime target is not verified."}>
        {systemIcon(system.system)} {systemLabel(system)}
      </span>)}
      <span className={`story-proof ${proofClass(step.status)}`}>{mark} {markName}</span>
    </button>);
    return parts;
  });

  return <section className="story-board" aria-label="Story lanes" style={{ "--story-lanes": lanes.length } as CSSProperties}>
    <div className="story-stage" ref={stage}>
      <div className="story-flow">
        {lanes.length > 1 && <p className="story-scroll-hint" hidden={!paint.scrolls}>Scroll sideways to see all modules.</p>}
        <div className="story-lane-headings">
          {lanes.map(lane => <strong key={lane} className={lane === activeLane ? "active" : undefined} title={lane}>
            <BrokenPath text={lane} />
          </strong>)}
        </div>
        <div className="story-timeline" ref={timeline}>
          {lanes.map((lane, position) => <div key={lane} className={lane === activeLane ? "story-rail active" : "story-rail"}
            style={{ gridColumn: position + 1, gridRow: `1 / ${row}` }} />)}
          <svg className="story-routes" aria-hidden="true">
            {paint.routes.map((route, position) => <g key={position}
              className={proofClass(route.status) + (route.current ? " now" : "")}>
              <path d={route.d} />
              <circle cx={route.end.x} cy={route.end.y} r={3.5} />
              {route.label && <text x={route.label.x} y={route.label.y} textAnchor="middle" className="story-route-label">
                {route.label.text}
              </text>}
              {route.current && motion && <circle r={5} className="story-moving-marker">
                <animateMotion path={route.d} dur="1.3s" fill="freeze" />
              </circle>}
            </g>)}
          </svg>
          {entries}
        </div>
      </div>
      {systems.size > 0 && <aside className="story-external-rail">
        <h3>External systems · static evidence</h3>
        {[...systems.values()].map(system => {
          const active = current.find(item => item.system === system.system);
          const evidence = active ?? system;
          return <div key={system.system} className={`story-external-card${active ? " active" : ""}`}
            data-system={system.system}>
            <strong>{systemIcon(system.system)} {system.label ?? system.system}</strong>
            <span>{evidence.binding === "unknown" ? "Binding unknown" : "Static call"}</span>
            {active && <span>{storyDirection(evidence)}</span>}
          </div>;
        })}
      </aside>}
      {paint.external && <svg className="story-external-routes" aria-hidden="true">
        <g className={paint.external.className}>
          <path d={paint.external.d} />
          <circle cx={paint.external.end.x} cy={paint.external.end.y} r={3.5} />
          <text x={paint.external.label.x} y={paint.external.label.y} className="story-external-label">
            {paint.external.label.text}
          </text>
          {paint.external.animate && <circle r={5} className="story-moving-marker">
            <animateMotion path={paint.external.d} dur="1.3s" fill="freeze" />
          </circle>}
          {paint.external.animate && paint.external.reversePath && <circle r={5} className="story-moving-marker">
            <animateMotion path={paint.external.reversePath} dur="1.3s" fill="freeze" />
          </circle>}
        </g>
      </svg>}
    </div>
  </section>;
}
