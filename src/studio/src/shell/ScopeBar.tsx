import { Fragment, type ReactNode } from "react";
import type { VerdictKey, Workspace } from "../workspace/contracts.js";
import { views, viewOwner } from "../workspace/design-navigation.js";
import type { DesignScope } from "../design-model/contracts.js";
import { itemLabel } from "./ArchitectureTree.js";

const VERDICT_BUTTONS: readonly VerdictKey[] = ["PASS", "CONDITIONAL_PASS", "FAIL", "UNKNOWN"];

function verdictLabel(word: VerdictKey): string {
  return word.replace("_", " ");
}

function freshnessLabel(verification: NonNullable<Workspace["verificationSummary"]>): string {
  if (verification.kind === "current") return "Current · fresh (matches tree)";
  if (verification.rescanning) return "Historical · rescanning";
  if (verification.contractChanged) return "Historical · contract changed";
  return `Historical · ${verification.freshness}`;
}

export function ScopeBar({
  workspace,
  designScope,
  verificationOpen = false,
  verificationVerdict = "",
  onSelectVerification,
  measurementsOpen,
  onMeasurementsOpenChange,
  noVerdictReason,
  rescanning,
  onRescan,
  draftContract,
  children,
}: {
  workspace: Workspace;
  designScope: DesignScope | null;
  verificationOpen?: boolean;
  verificationVerdict?: VerdictKey | "";
  onSelectVerification?: (verdict: VerdictKey | "", trigger: HTMLButtonElement, fromMeasurements?: boolean, section?: "gaps") => void;
  measurementsOpen: boolean;
  onMeasurementsOpenChange: (open: boolean) => void;
  noVerdictReason: string | undefined;
  rescanning: boolean;
  onRescan: () => Promise<void>;
  draftContract?: ReactNode;
  children?: ReactNode;
}) {
  const { tree, scope, view } = workspace;
  const design = workspace.mode === "design";
  const owner = designScope?.owner ?? scope.at(-1);
  const shownView = designScope?.view ?? view;
  const publishedChain = design && owner && tree ? tree.chain(owner.id) : [];
  const chain = publishedChain.length ? publishedChain : scope;
  const interfaceLabel = design && shownView === "interface" && owner;
  const origin = design && shownView !== "interface" && shownView !== "system" ? workspace.interfaceOrigin : null;
  const resolvedOrigin = origin
    ? (origin.owner.id === tree?.root.id ? tree.root : tree?.items.get(origin.owner.id))
    : undefined;
  const interfaceReturn = resolvedOrigin?.public?.length ? resolvedOrigin : null;

  const verification = workspace.verificationSummary;
  const revShort = verification?.contractRevision?.replace(/^sha256:/, "").slice(0, 8) ?? null;

  return <>
    <div className="studio-sub">
      <div className="studio-scope-heading">
      <nav id="scope-breadcrumbs" className="studio-crumb" aria-label="Current scope">
        {chain.map((item, index) => {
          const shown = index === 0 && item.id === "system" && tree?.root.id === "system" ? tree.root : item;
          const name = itemLabel(shown, index === 0);
          const current = index === chain.length - 1 && !interfaceLabel;
          return <Fragment key={item.id}>
            {index ? <span aria-hidden="true">/</span> : null}
            {current ? <strong aria-current="page">{name}</strong>
              : <button type="button" onClick={() => {
                if (design) workspace.open(item);
                else workspace.up(index);
              }}>{name}</button>}
          </Fragment>;
        })}
        {interfaceLabel ? <><span aria-hidden="true">/</span>
          <strong aria-current="page">{itemLabel(interfaceLabel)} interface</strong></> : null}
        {interfaceReturn ? <button type="button" className="studio-crumb-return"
          onClick={() => workspace.returnToInterface()}>
          ← Back to {itemLabel(interfaceReturn)} interface
        </button> : null}
      </nav>
      <h1 title={owner?.path ?? undefined}>{!design && owner?.kind === "module" && owner.path
        ? owner.path.split("/").at(-1) : owner ? itemLabel(owner) : "Architecture"}</h1>
      </div>
      {owner && (owner.kind === "system" || owner.kind === "part" || owner.kind === "component") ? <div className="studio-seg studio-depth" role="group" aria-label="Scope depth">
        <span>Depth</span>
        <button type="button" aria-pressed={workspace.depth === "direct"}
          onClick={() => workspace.setDepth("direct")}>Direct</button>
        <button type="button" aria-pressed={workspace.depth === "descendants"}
          onClick={() => workspace.setDepth("descendants")}>All descendants</button>
      </div> : null}
      {design ? <div className="studio-seg" role="group" aria-label="UML diagrams">
        <span>UML diagrams</span>
        {views.map(({ id, label, refusal }) => {
          const enabled = id === "system" || !!(tree && owner && viewOwner(id, tree, owner, workspace.selection));
          return <button key={id} type="button" disabled={!enabled} aria-pressed={shownView === id}
            title={enabled ? undefined : refusal} onClick={() => workspace.setView(id)}>{label}</button>;
        })}
      </div> : null}
      {children}
    </div>
    {verification ? <section id="verification-summary" className="studio-verification-strip" aria-label="Verification summary">
      <strong className="studio-verdict-badge" data-verdict={verification.status}>
        {verdictLabel(verification.status)}
        {workspace.verification.head?.verification?.contract_mode === "static_structure" ? " · Static" : ""}
      </strong>
      {workspace.verification.head?.contract_state ? <span id="contract-state" className="studio-verif-meta">
        {workspace.verification.head.contract_state}
      </span> : null}
      <span className="studio-verif-group" role="group" aria-label="Rules by verdict">
        {VERDICT_BUTTONS.map(word => <button key={word} type="button" className="studio-verif-count"
          data-verdict={word} aria-pressed={verificationOpen && verificationVerdict === word}
          onClick={event => onSelectVerification?.(word, event.currentTarget)}>
          {verdictLabel(word)} {verification.counts[word]}
        </button>)}
      </span>
      <button type="button" className="studio-verif-btn" data-verif-action="coverage"
        onClick={event => onSelectVerification?.("", event.currentTarget)}>
        Gaps {verification.gapsCount} · Undecided accesses {workspace.verification.head?.verification?.undecided_accesses ?? "not published"}
      </button>
      <details className="studio-measurements" open={measurementsOpen}>
      <summary onClick={event => {
        event.preventDefault();
        onMeasurementsOpenChange(!measurementsOpen);
      }}>Snapshot details</summary><div>
      <span className="studio-verif-group" role="group" aria-label="Rule counts">
        <span className="studio-verif-metric" data-metric="declared">
          Declared {verification.declaredRulesCount ?? "not published"}
        </span>
        {verification.builtinChecksCount !== null ? <span className="studio-verif-metric" data-metric="builtin">
          Built-in {verification.builtinChecksCount}
        </span> : null}
        <button type="button" className="studio-verif-btn" data-verif-action="evaluated"
          aria-pressed={verificationOpen && verificationVerdict === ""}
          onClick={event => onSelectVerification?.("", event.currentTarget, true)}>
          Evaluated {verification.evaluatedRulesCount ?? "not published"}
        </button>
      </span>

      <span className="studio-verif-group" role="group" aria-label="Proven violations and gaps">
        <button type="button" className="studio-verif-btn" data-verif-action="violations"
          onClick={event => onSelectVerification?.("FAIL", event.currentTarget, true)}>
          Violations {verification.findingsCount}
        </button>
        <button type="button" className="studio-verif-btn" data-verif-action="gaps"
          onClick={event => onSelectVerification?.("", event.currentTarget, true, "gaps")}>
          Gaps {verification.gapsCount}
        </button>
      </span>
      <span className="studio-verif-meta" title={verification.scope}>
        Scope: {verification.parts.length ? `${verification.parts.join(", ")} · ` : ""}{verification.scope}
      </span>
      <span className="studio-verif-meta" data-evaluated-revision={verification.contractRevision ?? ""}
        title={verification.contractRevision ?? undefined}>
        Contract rev: <code>{revShort ?? "not recorded"}</code>
      </span>
      <span className="studio-verif-meta" title={verification.snapshot}>
        Snapshot: <code>{verification.snapshot.slice(0, 8)}</code>
      </span>
      </div></details>
      <span className="studio-freshness" data-freshness={verification.freshness}
        data-snapshot-kind={verification.kind}>
        {freshnessLabel(verification)}
      </span>
    </section> : noVerdictReason ? <section id="no-verdict" className="studio-verification-strip" aria-label="No verdict">
      <span className="studio-verif-meta">{noVerdictReason}</span>
      <button type="button" id="studio-rescan-project" className="studio-verif-btn" disabled={rescanning}
        onClick={() => void onRescan()}>{rescanning ? "Rescanning…" : "Rescan"}</button>
      {draftContract}
    </section> : null}
  </>;
}
