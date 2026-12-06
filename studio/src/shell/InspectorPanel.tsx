import { useRef, useState, type ReactNode } from "react";

type Panel = "inspector" | "contract";

export function InspectorPanel({ design, inspector, contract, hiddenOnSmallScreen }: {
  design: boolean; inspector: ReactNode; contract: ReactNode; hiddenOnSmallScreen: boolean;
}) {
  const [chosen, setChosen] = useState<Panel>("inspector");
  const panel = design ? chosen : "inspector";
  const tabs = { inspector: useRef<HTMLButtonElement>(null), contract: useRef<HTMLButtonElement>(null) };
  return <aside id="selection-details" className={`studio-right${hiddenOnSmallScreen ? " studio-mobile-hidden" : ""}`}
    aria-label="Inspector">
    <div className="studio-panel-tabs" role="tablist" aria-label="Inspector tabs" onKeyDown={event => {
      if (!design || !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
      event.preventDefault();
      const next = event.key === "Home" ? "inspector" : event.key === "End" ? "contract"
        : panel === "inspector" ? "contract" : "inspector";
      setChosen(next);
      tabs[next].current?.focus();
    }}>
      <button type="button" role="tab" id="studio-tab-inspector" ref={tabs.inspector} aria-selected={panel === "inspector"}
        aria-controls="studio-inspector-content" tabIndex={panel === "inspector" ? 0 : -1}
        onClick={() => setChosen("inspector")}>Inspector</button>
      {design ? <button type="button" role="tab" id="studio-tab-contract" ref={tabs.contract} aria-selected={panel === "contract"}
        aria-controls="studio-inspector-content" tabIndex={panel === "contract" ? 0 : -1}
        onClick={() => setChosen("contract")}>Contract JSON</button> : null}
    </div>
    <div className="studio-inspector-content" id="studio-inspector-content" role="tabpanel"
      tabIndex={0} aria-labelledby={`studio-tab-${panel}`}>
      {panel === "contract" ? contract : inspector}
    </div>
    {design ? <p className="studio-inspector-footer">Authoring and MCP editing: not available in this build.</p> : null}
  </aside>;
}
