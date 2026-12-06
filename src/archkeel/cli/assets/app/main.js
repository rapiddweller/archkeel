import { jsx as _jsx } from "react/jsx-runtime";
import { createRoot } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./app.css";
import { App } from "./App.js";
const host = document.getElementById("studio-app");
if (!host)
    throw new Error("Missing Studio host.");
createRoot(host).render(_jsx(App, {}));
