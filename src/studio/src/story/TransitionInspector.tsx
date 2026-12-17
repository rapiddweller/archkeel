import type { ReactNode } from "react";
import type { StoryStep } from "../model/story-model.js";
import { stepName } from "./proof.js";
import { eventLabel, stepEvidence, storyOrder } from "./transition-evidence.js";

function Row({ kind, title, children }: { kind: string; title: string; children: ReactNode }) {
  return <div data-evidence={kind}><dt>{title}</dt><dd>{children}</dd></div>;
}

// Four separate rows, so that a claim or a missing call never reads as a checked or an observed step.
export function TransitionInspector({ steps, index, onGo }: {
  steps: readonly StoryStep[]; index: number; onGo(index: number): void;
}) {
  const step = steps[index];
  const { checked, claims, missing } = stepEvidence(step, index);
  const { occurrences, next, destinations } = storyOrder(steps, index);
  const from = index ? steps[index - 1] : null;
  return <section className="story-box transition-inspector" aria-label="Transition evidence">
    <h3>Transition</h3>
    <p>{from ? `${stepName(from)} · ${eventLabel(step, index)} → ${stepName(step)}` : `Start · ${stepName(step)}`}</p>
    <dl>
      <Row kind="checked" title="Checked static call">
        {index === 0 ? "Not applicable. The first step is a definition."
          : checked.length ? checked.map(call => {
            const site = call.evidence?.find(item => item.role !== "declaration");
            return <p key={call.id}>{call.expression ?? call.id}{site && ` · ${site.path}:${site.line}`}</p>;
          }) : "None"}
      </Row>
      <Row kind="claim" title="Claim">{claims.length ? claims.map((claim, i) => <p key={i}>{claim}</p>) : "None"}</Row>
      <Row kind="missing" title="Missing evidence">{missing ? <span className="unknown">{missing}</span> : "None"}</Row>
      <Row kind="runtime" title="Runtime observation">None. The checked story publishes static evidence only.</Row>
    </dl>
    <h3>Story order</h3>
    {occurrences.length > 1 && <p data-order="repeated">
      Repeated name at steps {occurrences.map(position => position + 1).join(", ")}.</p>}
    {destinations > 1 && <p data-order="branch">Branch: the story continues to {destinations} different names after this name.</p>}
    {next.length ? <ul>{next.map(item => <li key={item.index}>
      <button type="button" className="detail-btn" aria-current={item.index === index + 1 ? "step" : undefined}
        onClick={() => onGo(item.index)}>
        Step {item.index + 1} · {item.event} → {item.node}{item.index === index + 1 && " · next of this step"}</button>
    </li>)}</ul> : <p>The story ends here.</p>}
    <p className="meta">Story order is the author's order. It does not prove the execution order,
      a condition, an execution count or a cost.</p>
  </section>;
}
