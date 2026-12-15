import { useEffect, useRef, useState } from "react";
import type { StoryStep } from "../model/story-model.js";
import { proofMark, stepName, stepProof, transitionLabel } from "./proof.js";
import "./transitions.css";

function Endpoint({ step }: { step: StoryStep }) {
  return <span title={step.node}>
    <strong>{stepName(step)}</strong>
    <small>{step.lane ?? step.node}</small>
  </span>;
}

// Group exact story names. A return to a caller repeats its name without a second call.
export function StoryTransitions({ steps, index, onGo }: {
  steps: readonly StoryStep[]; index: number; onGo(index: number): void;
}) {
  const [query, setQuery] = useState("");
  const [repeats, setRepeats] = useState(false);
  const selected = useRef<HTMLButtonElement>(null);
  useEffect(() => { selected.current?.scrollIntoView({ block: "nearest" }); }, [index]);
  const first = new Map<string, number>();
  const repeated = new Set<string>();
  steps.forEach(({ node }, i) => {
    if (first.has(node)) repeated.add(node);
    else first.set(node, i);
  });
  const term = query.toLowerCase().trim();
  const shown = steps.flatMap((step, i) => {
    if (repeats && !repeated.has(step.node)) return [];
    const proof = stepProof(step, i);
    const [mark, label] = proofMark(proof);
    const event = i === 0 ? "Start" : transitionLabel(step.transition) ?? step.transition ?? "call";
    if (term && ![step.node, step.title, step.note, step.question, step.reason, step.expression, event, label,
        step.lane, steps[i - 1]?.node, ...step.calls?.map(call => call.expression) ?? []]
      .some(text => text?.toLowerCase().includes(term))) return [];
    const original = first.get(step.node);
    return [<button type="button" key={i} className="transition-step"
      ref={index === i ? selected : undefined} aria-current={index === i ? "step" : undefined}
      aria-controls="details" onClick={() => onGo(i)}>
      <span className="meta">{i + 1}</span>
      {i ? <Endpoint step={steps[i - 1]} /> : <span>Definition</span>}
      <span className="transition-event">{event} →</span>
      <Endpoint step={step} />
      <span><span className={`story-proof ${proof}`}>{mark} {label}</span>
        {original !== undefined && original !== i && <small>Same name as step {original + 1}</small>}
      </span>
    </button>];
  });
  return <section className="story-transitions" aria-label="Story transitions">
    <div className="transition-filter">
      <h2>Transitions</h2>
      <input id="transition-search" type="search" aria-label="Find a transition or author note"
        placeholder="Find a step, error or condition" value={query} onChange={event => setQuery(event.target.value)} />
      <button id="story-repeats" type="button" aria-pressed={repeats}
        onClick={() => setRepeats(!repeats)}>Repeated names</button>
      <span role="status">{shown.length} of {steps.length} steps</span>
    </div>
    <p>Story order only. Select a step to inspect its evidence. Check guards and error paths in source.
      Repeated names include returns. Execution counts and duration are unknown.</p>
    <div className="transition-header"><span>#</span><span>From</span><span>Event</span><span>To</span><span>Evidence</span></div>
    {shown}
    {!shown.length && <p>No steps match these filters.</p>}
  </section>;
}
