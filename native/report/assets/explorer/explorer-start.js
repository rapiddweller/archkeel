// The page loader of Studio: it hands the layout engine of this page to the Studio bundle.
// The page owns the `ArchkeelReportPlacement` global (report-placement.js); Studio reads none.
import { mount } from "/explorer-app.js";

const host = document.getElementById("studio-app");
if (!host) throw new Error("Missing Studio host.");
// The lookup stays lazy: the layout can be replaced after this script starts.
mount(host, (graph) => window.ArchkeelReportPlacement.layout(graph));
