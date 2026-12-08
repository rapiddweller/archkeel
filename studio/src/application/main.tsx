import { createRoot } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./app.css";
import { LayoutContext } from "../uml/use-placement.js";
import { App } from "./App.js";

const host = document.getElementById("studio-app");
if (!host) throw new Error("Missing Studio host.");
createRoot(host).render(
  <LayoutContext.Provider value={(graph) => window.ArchkeelReportPlacement.layout(graph)}>
    <App />
  </LayoutContext.Provider>,
);
