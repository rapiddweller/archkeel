import { createRoot, type Root } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./app.css";
import "./panels.css";
import "./workspace.css";
import { layoutGraph } from "../uml/layout-engine.js";
import { LayoutContext, type LayoutPort } from "../uml/use-placement.js";
import { App } from "./App.js";

export { layoutGraph };

const roots = new WeakMap<HTMLElement, Root>();

// The one composition root. The page gives no layout, so the real engine runs; a caller can give another
// function for the same parameter. A second call for one host replaces the app of the first.
export function mount(host: HTMLElement, layout: LayoutPort = layoutGraph): void {
  roots.get(host)?.unmount();
  const root = createRoot(host);
  roots.set(host, root);
  root.render(
    <LayoutContext.Provider value={layout}>
      <App />
    </LayoutContext.Provider>,
  );
}

const host = document.getElementById("studio-app");
if (!host) throw new Error("Missing Studio host.");
mount(host);
