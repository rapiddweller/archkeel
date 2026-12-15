import type { VerificationRule } from "../model/verification-model.js";

// Navigation for the engineering questions in AGENTS.md. Kinds point to related checks.
// Only the published rule says what was checked, for which project and with which result.
export const views = ["Architecture", "Interfaces", "Scenarios", "Atlas", "Compare", "Verification"] as const;
export type ReviewView = typeof views[number];
type Principle = "SPOT" | "DRY" | "KISS" | "YAGNI" | "SoC" | "Encapsulation" | "Type safety" | "Integrity";
export interface ReviewQuestion {
  id: string;
  title: string;
  view: ReviewView;
  principles: readonly Principle[];
  ask: string;
  probe: string;
  kinds?: readonly string[];
}

export const reviewQuestions: readonly ReviewQuestion[] = [
  { id: "Q01", title: "Zombie legacy", view: "Compare", principles: ["YAGNI"],
    ask: "Which callers still use the old path?", probe: "Check external clients and migrations before you remove it." },
  { id: "Q02", title: "Dual authority", view: "Compare", principles: ["SPOT", "DRY"],
    ask: "Who owns the decision that both sites make?", probe: "Try the same boundary value at both sites. Check whether their policies should agree." },
  { id: "Q03", title: "Silent fallbacks", view: "Scenarios", principles: ["Integrity"],
    ask: "What replaces missing evidence?", probe: "Remove a required input. Can a default still produce an apparent success?" },
  { id: "Q04", title: "Needless abstractions", view: "Atlas", principles: ["KISS", "YAGNI"],
    ask: "Which consumer needs this abstraction?", probe: "Trace a direct call. Which validation, translation or isolation would disappear?" },
  { id: "Q05", title: "Pass-through layers", view: "Scenarios", principles: ["KISS"],
    ask: "Which step only forwards arguments?", probe: "Check for an actual policy or trust boundary before removing a step." },
  { id: "Q06", title: "Dead code", view: "Atlas", principles: ["YAGNI"],
    ask: "Which definitions lack an observed user?", probe: "Check external entry points, callbacks and scan coverage.", kinds: ["unused_public"] },
  { id: "Q07", title: "Meaningless stubs", view: "Atlas", principles: ["YAGNI"],
    ask: "Does this operation ignore its inputs?", probe: "Find two inputs that require different results. Exclude intentional test doubles." },
  { id: "Q08", title: "Duplicate representations", view: "Compare", principles: ["SPOT", "DRY"],
    ask: "Which fields describe the same fact?", probe: "Change one field. Does another owner need to repeat the change?" },
  { id: "Q09", title: "Encapsulation leaks", view: "Architecture", principles: ["Encapsulation", "SoC"],
    ask: "Does the consumer use a public operation or reach into an implementation?", probe: "Check a permitted type transfer against a read of one of its members.",
    kinds: ["complete_requires", "interface_boundary", "forbidden_dependency", "sibling_isolation"] },
  { id: "Q10", title: "Excessive public API", view: "Interfaces", principles: ["YAGNI", "Encapsulation"],
    ask: "Who needs each published operation?", probe: "Check supported external clients before narrowing the port.", kinds: ["unused_public"] },
  { id: "Q11", title: "Weak typing", view: "Interfaces", principles: ["Type safety"],
    ask: "Which signature loses information?", probe: "A matching signature can still accept an opaque value. Inspect the declared type and its use.",
    kinds: ["signature_conformity", "forbidden_construct"] },
  { id: "Q12", title: "Parameter complexity", view: "Interfaces", principles: ["Type safety", "KISS"],
    ask: "Which parameters travel together?", probe: "Compare real calls. A long signature alone does not justify a new type." },
  { id: "Q13", title: "Defensive overengineering", view: "Scenarios", principles: ["KISS", "YAGNI"],
    ask: "Where does a caller repeat a check?", probe: "Check whether untrusted data enters between the two checks." },
  { id: "Q14", title: "Implicit state machines", view: "Scenarios", principles: ["SoC", "Integrity"],
    ask: "Which events change the allowed states?", probe: "Try to reach a contradictory pair of flags. Verify the transition with a test." },
  { id: "Q15", title: "Ownership violations", view: "Architecture", principles: ["SPOT", "SoC"],
    ask: "Who owns this module and who makes the decision?", probe: "Even a module with one owner can implement another component’s policy.", kinds: ["complete_assignment"] },
  { id: "Q16", title: "Circular dependencies", view: "Architecture", principles: ["SoC"],
    ask: "Which dependency closes the cycle?", probe: "Follow each directed edge back to its starting point. Check the source of each hop.", kinds: ["no_component_cycles"] },
  { id: "Q17", title: "Repeated processing", view: "Scenarios", principles: ["DRY"],
    ask: "Which step processes the same input again?", probe: "Check input revision and execution count. Two call sites may run on different paths." },
  { id: "Q18", title: "Performance traps", view: "Scenarios", principles: ["KISS"],
    ask: "What work grows with the input?", probe: "Double the input and measure time and call count. A static edge has no duration." },
  { id: "Q19", title: "Excessive permissions", view: "Architecture", principles: ["Encapsulation", "YAGNI"],
    ask: "Which grants exceed observed access?", probe: "Check the approved scope and rare users before reducing access.",
    kinds: ["complete_requires", "external_dependency_scope", "complete_external_scope", "layer_order"] },
  { id: "Q20", title: "False completeness", view: "Verification", principles: ["Integrity"],
    ask: "What evidence is missing or cut?", probe: "Compare delivered and total rows. Check coverage even when there are no findings." },
  { id: "Q21", title: "Evidence loss", view: "Verification", principles: ["Integrity", "SPOT"],
    ask: "Can a reviewer follow the exact finding to source?", probe: "Select two findings on one edge and compare their IDs, snapshot and locations." },
  { id: "Q22", title: "Cosmetic refactoring", view: "Compare", principles: ["SoC", "KISS"],
    ask: "Which responsibility moved?", probe: "Compare owners and callers before and after the split. File count alone gives no answer." },
  { id: "Q23", title: "Test slop", view: "Verification", principles: ["Integrity"],
    ask: "Which test detects the wrong behavior?", probe: "Change the decision and check which assertion fails. A reference alone proves no outcome." },
  { id: "Q24", title: "Documentation drift", view: "Verification", principles: ["SPOT", "Integrity"],
    ask: "Does the documented example match a real caller?", probe: "Run the example on the same revision. Compare the arguments, output and error path." },
];

export function reviewSelection(principle: string, search: string, view: string) {
  const keyword = search.toLowerCase().trim();
  return reviewQuestions.filter(q => (!view || q.view === view)
    && (!principle || q.principles.some(p => p === principle))
    && [q.id, q.title, q.ask, q.view, ...q.principles].some(value => value.toLowerCase().includes(keyword)));
}

export function relatedRules(question: ReviewQuestion, rows: readonly VerificationRule[]) {
  return rows.filter(rule => question.kinds?.includes(rule.kind));
}
