import type { StoryExternal, StorySite, StoryStep } from "../model/story-model.js";

type ProofMark = readonly [string, string];
const unknownMark: ProofMark = ["?", "Unknown"];
const proofMarks = new Map<string, ProofMark>([
  ["proven", ["✓", "Proven"]], ["claim", ["✎", "Claim"]], ["declared", ["◇", "Declared"]],
  ["recorded", ["◇", "Recorded"]], ["resolved", ["✓", "Resolved"]],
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
  steps.slice(0, index + 1).forEach((step, position) => {
    const status = stepProof(step, position);
    counts.set(status, (counts.get(status) ?? 0) + 1);
  });
  return [...counts].map(([status, count]) => `${count} ${proofMark(status)[1].toLowerCase()}`).join(" · ");
}

const serviceNames = new Map([
  ["postgresql", "PostgreSQL"], ["postgres", "PostgreSQL"], ["mongodb", "MongoDB"],
  ["redis", "Redis"], ["sqlite", "SQLite"], ["relational_database", "SQL database"],
  ["kafka", "Kafka"], ["rabbitmq", "RabbitMQ"], ["object_storage", "Object storage"],
]);

export function serviceName(system: StoryExternal): string {
  return system.label && system.label !== system.system
    ? system.label : serviceNames.get(system.system) ?? system.system;
}

function located(site: StorySite): boolean {
  return Boolean((site.path ?? site.file)?.trim()) && (site.line ?? 0) > 0;
}

// A published call relation counts only when it is resolved and has a located call site.
export function checkedCalls(step: StoryStep) {
  return (step.calls ?? []).filter(edge => edge.kind === "call" && edge.resolution === "resolved" &&
    edge.target && edge.evidence?.some(site => site.role !== "declaration" && located(site)));
}

export function routeStyle(step: StoryStep): string {
  if (step.status !== "resolved" && step.status !== "proven") return proofClass(step.status);
  const call = !step.transition || step.transition === "call";
  return call && checkedCalls(step).length ? "resolved" : "unknown";
}

// The first step describes a definition. Later steps describe the incoming connection.
export function stepProof(step: StoryStep, index: number): string {
  return index === 0 ? proofClass(step.status) : routeStyle(step);
}

export function observed(system: StoryExternal): boolean {
  return system.status === "observed_call" && system.evidence.some(located);
}

function directed(system: StoryExternal): boolean {
  return observed(system) && Boolean(system.direction_evidence?.some(located)) &&
    (system.direction === "reads" || system.direction === "writes" || system.direction === "reads_writes");
}

export function serviceStyle(system: StoryExternal) {
  if (system.status === "claim") return "claim";
  return directed(system) && system.binding === "external" ? "observed" : "unknown";
}

const directions = new Map([
  ["reads", "Reads"], ["writes", "Writes"], ["reads_writes", "Reads and writes"], ["touches", "Uses"],
]);

export function storyDirection(system: StoryExternal): string {
  const action = directions.get(system.direction ?? "");
  if (system.status === "claim") return action ? action + " · Claim" : "Claim";
  if (!directed(system) || !action)
    return "Direction unknown";
  return action + " · static";
}

const transitions = new Map([["return", "return"], ["process_request", "request"], ["process_response", "response"]]);
export const transitionLabel = (transition: string | undefined) => transitions.get(transition ?? "");

export function systemLabel(system: StoryExternal): string {
  return serviceName(system) + (observed(system) && system.binding !== "external" ? " · binding unknown" : "");
}

export function stepName(step: StoryStep): string {
  return step.function ?? step.node;
}
