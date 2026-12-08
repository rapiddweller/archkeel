import { createRoot } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./app.css";
import { LayoutContext, type LayoutPort } from "../uml/use-placement.js";
import { App } from "./App.js";

// The page loader passes the layout engine of its own page: Studio reads no global.
export function mount(host: HTMLElement, layout: LayoutPort): void {
  createRoot(host).render(
    <LayoutContext.Provider value={layout}>
      <App />
    </LayoutContext.Provider>,
  );
}
