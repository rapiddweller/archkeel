import ELK from "elkjs/lib/elk.bundled.js";
import type { ElkNode } from "elkjs";

let engine: InstanceType<typeof ELK> | null = null;

// The layout blocks the page; one painted frame first lets the canvas show that it is arranging.
// A page that never gets a frame (a throttled tab, a headless run under load) must still arrange: the
// fallback timer cancels the pending animation frame and ends the wait.
const painted = (): Promise<void> =>
  new Promise((done) => {
    if (typeof requestAnimationFrame !== "function" || document.hidden) return done();
    let settled = false;
    let frame = 0;
    const finish = () => {
      if (settled) return;
      settled = true;
      clearTimeout(fallback);
      if (typeof cancelAnimationFrame === "function" && frame) cancelAnimationFrame(frame);
      done();
    };
    const fallback = setTimeout(() => { finish(); }, 100);
    frame = requestAnimationFrame(() => setTimeout(() => { finish(); }, 0));
  });

// The one layout engine of Studio: the pinned ELK, shared by every board and map page.
export async function layoutGraph(graph: ElkNode): Promise<ElkNode> {
  engine ??= new ELK();
  await painted();
  return engine.layout(graph);
}
