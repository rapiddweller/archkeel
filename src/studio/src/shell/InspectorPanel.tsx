import { Drawer } from "./Drawer.js";
import { useRef, type ReactNode } from "react";

type Panel = "inspector" | "contract" | "edit" | "changes";
export type InspectorTab = Panel;

export function InspectorPanel({ treeOpen, design, tab, onTab, inspector, contract, edit, changes, pending, hiddenOnSmallScreen }: {
  tab: Panel; onTab(next: Panel): void;
  design: boolean; inspector: ReactNode; contract: ReactNode; edit: ReactNode; changes: ReactNode; pending: number;
  treeOpen: boolean; hiddenOnSmallScreen: boolean;
}) {
  const chosen = tab;
  const setChosen = onTab;
  const panel = design || chosen === "edit" || chosen === "changes" ? chosen : "inspector";
  const order: Panel[] = design ? ["inspector", "contract", "edit", "changes"] : ["inspector", "edit", "changes"];
  const tabs = {
    inspector: useRef<HTMLButtonElement>(null), contract: useRef<HTMLButtonElement>(null),
    edit: useRef<HTMLButtonElement>(null), changes: useRef<HTMLButtonElement>(null),
  };
  const labels = { inspector: "Inspector", contract: "Contract JSON", edit: "Edit", changes: pending ? `Changes (${pending})` : "Changes" };
  return <Drawer side="right" besideTree={treeOpen} hiddenOnSmallScreen={hiddenOnSmallScreen}>
    <div className="studio-panel-tabs" role="tablist" aria-label="Inspector tabs" onKeyDown={event => {
      if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
      event.preventDefault();
      const at = order.indexOf(panel);
      const next = event.key === "Home" ? order[0] : event.key === "End" ? order[order.length - 1]
        : order[(at + (event.key === "ArrowRight" ? 1 : order.length - 1)) % order.length];
      setChosen(next);
      tabs[next].current?.focus();
    }}>
      {order.map(id => <button key={id} type="button" role="tab" id={`studio-tab-${id}`} ref={tabs[id]}
        aria-selected={panel === id} aria-controls="studio-inspector-content" tabIndex={panel === id ? 0 : -1}
        onClick={() => setChosen(id)}>{labels[id]}</button>)}
    </div>
    <div className="studio-inspector-content" id="studio-inspector-content" role="tabpanel"
      tabIndex={0} aria-labelledby={`studio-tab-${panel}`}>
      {/* Keep Inspector, Edit and Changes mounted so tab switches preserve loaded relations and drafts. */}
      <div hidden={panel !== "inspector"}>{inspector}</div>
      {panel === "contract" ? contract : null}
      <div hidden={panel !== "edit"}>{edit}</div>
      <div hidden={panel !== "changes"}>{changes}</div>
    </div>
  </Drawer>;
}
