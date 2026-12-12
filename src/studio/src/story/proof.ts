import type { StoryExternal, StoryStep } from "../model/story-model.js";

type ProofMark = readonly [string, string];
const unknownMark: ProofMark = ["?", "Unknown"];
const proofMarks = new Map<string, ProofMark>([
  ["proven", ["✓", "Proven"]], ["claim", ["✎", "Claim"]], ["declared", ["◇", "Declared"]],
  ["recorded", ["◇", "Recorded"]], ["resolved", ["◇", "Resolved"]],
  ["unknown", unknownMark], ["missing", ["×", "Missing"]],
]);

export function proofMark(status: string): ProofMark {
  return proofMarks.get(status) ?? unknownMark;
}

// The CSS class of a status. A status without a mark reads as unknown.
export function proofClass(status: string): string {
  return proofMarks.has(status) ? status : "unknown";
}

export function storyStatus(steps: readonly StoryStep[], index: number): string {
  const counts = new Map<string, number>();
  for (const step of steps.slice(0, index + 1)) counts.set(step.status, (counts.get(step.status) ?? 0) + 1);
  return [...counts].map(([status, count]) => `${count} ${proofMark(status)[1].toLowerCase()}`).join(" · ");
}

export function systemIcon(system: string): string {
  if (["relational_database", "mongodb", "redis", "postgresql", "sqlite"].includes(system)) return "⛁";
  if (["kafka", "rabbitmq"].includes(system)) return "⇄";
  return "◇";
}

const directions = new Map([
  ["reads", "Reads · static"], ["writes", "Writes · static"], ["reads_writes", "Reads and writes · static"],
]);

export function storyDirection(system: StoryExternal): string {
  if (!system.direction_evidence?.length) return "Direction unknown";
  return directions.get(system.direction ?? "") ?? "Direction unknown";
}

const transitions = new Map([["return", "return"], ["process_request", "request"], ["process_response", "response"]]);
export const transitionLabel = (transition: string | undefined) => transitions.get(transition ?? "");

// An external system counts as observed only with static evidence. A claim without evidence is not drawn.
export function observedSystems(step: StoryStep): StoryExternal[] {
  return (step.external ?? []).filter(system => system.status === "observed_call" && system.evidence.length > 0);
}

export function systemLabel(system: StoryExternal): string {
  return (system.label ?? system.system) + (system.binding === "unknown" ? " · binding unknown" : "");
}

export function stepName(step: StoryStep): string {
  return step.function ?? step.node;
}
