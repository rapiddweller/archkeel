import ELK from "elkjs/lib/elk.bundled.js";
import type { ElkNode } from "elkjs";

let engine: InstanceType<typeof ELK> | null = null;

// The layout blocks the page; one painted frame first lets the canvas show that it is arranging.
// A page that never gets a frame (a throttled tab, a headless run under load) must still arrange: the
// timer ends the wait, because the frame only lets the canvas show its notice first.
const painted = (): Promise<void> =>
  new Promise((done) => {
    if (typeof requestAnimationFrame !== "function" || document.hidden) return done();
    const fallback = setTimeout(done, 100);
    requestAnimationFrame(() => setTimeout(() => { clearTimeout(fallback); done(); }, 0));
  });

// The one layout engine of Studio: the pinned ELK, shared by every board and map page.
export async function layoutGraph(graph: ElkNode): Promise<ElkNode> {
  engine ??= new ELK();
  await painted();
  return engine.layout(graph);
}
