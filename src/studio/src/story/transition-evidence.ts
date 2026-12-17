import type { StoryStep } from "../model/story-model.js";
import { checkedCalls, serviceName, stepProof, storyDirection, transitionLabel } from "./proof.js";

interface Continuation {
  index: number;
  node: string;
  event: string;
}

// Each list holds only published fields of the checked step. The story record has no runtime observation.
interface StepEvidence {
  checked: NonNullable<StoryStep["calls"]>;
  claims: string[];
  missing: string | null;
}

export function eventLabel(step: StoryStep, index: number): string {
  return index === 0 ? "Start" : transitionLabel(step.transition) ?? step.transition ?? "call";
}

// Story order only. A repeated name or a second continuation does not show an execution count or a condition.
// Each occurrence keeps its own continuation: two steps to the same name can carry different claims and evidence.
export function storyOrder(steps: readonly StoryStep[], index: number) {
  const { node } = steps[index];
  const occurrences = steps.flatMap((step, position) => step.node === node ? [position] : []);
  const next: Continuation[] = occurrences.flatMap(position => {
    const after = steps[position + 1];
    return after ? [{ index: position + 1, node: after.node, event: eventLabel(after, position + 1) }] : [];
  });
  return { occurrences, next, destinations: new Set(next.map(item => item.node)).size };
}

export function stepEvidence(step: StoryStep, index: number): StepEvidence {
  const proof = stepProof(step, index);
  const claims = [
    ...step.note ? [step.note] : [],
    ...step.question ? [step.question] : [],
    ...(step.external ?? []).filter(system => system.status === "claim")
      .map(system => `${serviceName(system)} · ${storyDirection(system)}`),
  ];
  const missing = proof === "resolved" || proof === "recorded" ? null
    : proof === "claim" ? "The author claims this step. The story check looks for no call."
      : step.reason ?? "The story publishes no checked evidence for this step.";
  return { checked: checkedCalls(step), claims, missing };
}
