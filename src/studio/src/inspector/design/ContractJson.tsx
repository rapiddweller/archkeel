import "./design-inspector.css";
import { useState } from "react";
import type { ContractJsonProps } from "../../design-model/contracts.js";
import { contractText } from "./view-model.js";

type CopyState = "idle" | "copied" | "failed";

const COPY_LABEL: Record<CopyState, string> = { idle: "Copy", copied: "Copied", failed: "Copy failed" };

// The parent keys this button by the text, so a new selection resets the label.
function CopyButton({ text }: { text: string }) {
  const [state, setState] = useState<CopyState>("idle");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setState("copied");
    } catch {
      setState("failed");
    }
  };
  return <button type="button" className="di-button" onClick={copy}>{COPY_LABEL[state]}</button>;
}

export function ContractJsonView({ scope, selectedId }: ContractJsonProps) {
  const contract = contractText(scope, selectedId);
  if (contract === null) {
    return <section className="di" aria-label="Contract JSON">
      <p className="di-muted di-pad">No contract node is published for this item.</p>
    </section>;
  }
  return <section className="di" aria-label="Contract JSON">
    <header className="di-head">
      <span className="di-label">Contract JSON</span>
      <p className="di-mono di-path">{contract.path ?? "No contract path published"} · parsed node as published</p>
    </header>
    <div className="di-body">
      <div className="di-actions">
        <CopyButton key={contract.text} text={contract.text} />
        <span className="di-muted">Parsed node, not the original file bytes.</span>
      </div>
      <pre className="di-json" tabIndex={0} aria-label="Parsed contract node, read-only">{contract.text}</pre>
    </div>
  </section>;
}
