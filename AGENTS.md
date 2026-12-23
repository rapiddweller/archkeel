# AGENTS.md

## Product mission: Measure deeply. Govern structurally. Prove selectively.

The contract defines what we govern. It does not define the limits of what we can observe.

Follow [AD-4107](docs/architecture/decisions/ad-4107-govern-structural-boundaries.md)
and the [shipbuilding map](docs/architecture/boundaries-interfaces-evidence.md).
The contract describes intent. Source code implements it. Collectors supply evidence.
Model derives relationships. Only Eval decides counting units and verdicts.
Report, CLI, Studio and MCP preserve those decisions.

Protect ownership, responsibilities, dependencies, layers, interfaces and encapsulation.
An internal refactoring that preserves all commitments must not require a contract edit.
Keep binding decisions, measurements, engineering observations and missing coverage distinct.
The release target is zero FAIL and zero UNKNOWN for binding decisions.
FAIL > UNKNOWN > CONDITIONAL PASS (approved premises) > PASS. Absence requires coverage.

### Before extending language analysis ([AD-4406](docs/architecture/decisions/ad-4406-measure-deeply-govern-structurally-prove-selectively.md))

Classify the work first.

- **A. Evidence acquisition.** The evidence is useful and not yet available. Improve the collector.
  Use the compiler or parser first. No binding rule is needed.
- **B. Architectural evaluation.** Name the rule, boundary, counting unit and missing fact.
  If the evidence exists, implement in Eval. If missing evidence can change a decision, retain UNKNOWN
  with its cause and next action.
- **C. Semantic completeness.** The goal is to remove every unresolved reference or to copy compiler
  work by heuristics. Stop and challenge.

A new capability needs a consumer that exists today, a measured cost and a stage
([AD-4454](docs/architecture/decisions/ad-4454-budget-evidence-collection-by-consumer-and-cost.md), B).
Compiler and semantic analysis run only on request. Syntax inventory is the default (AD-4454, C).

**Hydra stop rule.** After two failed approaches on one edge case, stop. Restate the requirement,
name the decision that benefits, evaluate established tools, and decide if an explicit limit is
acceptable. Record the limit. Sunk cost is never a reason to continue.

Never optimize a count by changing application code, hiding observations or weakening coverage.
Do not pursue complete language semantics as a product goal. Report conflicting rules or tests
and correct them at their owner with a counterexample. Do not work around them.

## Protect the architecture

This rule ranks above every functional goal, every speed goal and every green test.
A green test never justifies a bad architecture decision.

Before you change code, answer these questions in your report:

1. What is the actual cause?
2. Which module owns this responsibility?
3. Which existing interface can you use?
4. Does the architecture become simpler or more complex?
5. Do the owner decisions and the seven guarantees stay true (process, ownership, interfaces, decision authority,
   information integrity, extensibility, simplicity)?

- Fix the cause in the owning module. Do not fix the symptom downstream.
- Do not bypass a responsibility boundary. No second resolution, no duplicated decision logic, no parallel source of truth.
- Add no wrapper, adapter, special path or fallback without a proven need.
- Language-specific work stays in the producer of that language.
- Do not weaken validation, coverage, contracts or tests.
- Do not create an artificial data structure only so that a view can show something.
- Do not trade correctness for speed.

The independent reviewer judges the architecture effect of the whole delta, not only its function.
If a clean solution needs more time, take the time. If an architecture decision is needed, escalate it to the owner.

## Engineering quality gate

Apply Q01–Q24 to every file you read, every code change, every delegated task and every
independent review. Inspect existing code and new code as you follow a change from its caller
to its owner and back. Include this gate in each task brief. Check it during design, implementation
and verification. Do not defer it to a cleanup pass.

| ID | Pattern | Required investigation |
| --- | --- | --- |
| Q01 | Zombie legacy | Find old implementations that remain after replacement. |
| Q02 | Dual authority | Find multiple owners of the same semantic information. |
| Q03 | Silent fallbacks | Find defaults, guesses or obsolete data that replace missing canonical information. |
| Q04 | Needless abstractions | Check that each class, protocol, wrapper and service has demonstrated value. |
| Q05 | Pass-through layers | Find layers that only forward arguments or rename operations. |
| Q06 | Dead code | Find unused functions, classes, parameters, imports and branches. |
| Q07 | Meaningless stubs | Find functions that ignore inputs or always return a constant. |
| Q08 | Duplicate representations | Find DTOs, models or schemas that express the same meaning. |
| Q09 | Encapsulation leaks | Check whether consumers access another module's internal state or implementation. |
| Q10 | Excessive public API | Check each public export for a real consumer or an approved requirement. |
| Q11 | Weak typing | Look for generic dictionaries, arbitrary strings, `Any` and unstructured results. |
| Q12 | Parameter complexity | Check long positional signatures, repeated parameter groups and nested tuples. |
| Q13 | Defensive overengineering | Find unnecessary checks, broad exception handling and speculative recovery. |
| Q14 | Implicit state machines | Trace scattered flags, contradictory states and undocumented transitions. |
| Q15 | Ownership violations | Find consumers that implement business logic owned by a provider. |
| Q16 | Circular dependencies | Check for mutually dependent responsibilities and misplaced types. |
| Q17 | Repeated processing | Trace repeated file reads, parsing, hashing, resolution and serialization. |
| Q18 | Performance traps | Check nested traversals, repeated lookups and accidental quadratic work. |
| Q19 | Excessive permissions | Check broad architecture grants and accidental publication of internal types. |
| Q20 | False completeness | Remove evidence and check that missing evidence cannot imply success or completeness. |
| Q21 | Evidence loss | Trace identities, provenance, source locations, errors and coverage through each boundary. |
| Q22 | Cosmetic refactoring | Check that each file split or new layer improves the division of responsibilities. |
| Q23 | Test slop | Find weak assertions, duplicate tests and tests that preserve obsolete behavior. |
| Q24 | Documentation drift | Compare documentation, help, schemas and examples with the implementation. |

Before you mark any work done, check all 24 patterns against the integrated change. The independent
reviewer must challenge the result with counter-examples and inspect open review comments. Report
findings by ID with the affected code, evidence, correction and verification. Distinguish existing
findings from regressions. Fix defects in scope at their owner and repeat the affected checks.
State what you could not verify. An unchecked claim or unresolved defect in scope keeps the task open.
For Q20, distinguish truncated results (`delivered < total` or `truncated: true`) from proven absence (`total == 0`).

## The principles

- Write in [Simplified Technical English](CONTRIBUTING.md#write-in-simplified-technical-english), about 80 %
  of ASD-STE100: docs, decision records, contract rationales, commit and PR text, agent briefs and agent reports.
- Engineering: one source of truth (SPOT), separation of concerns (SoC), no duplicated knowledge (DRY),
  the simplest design that works (KISS). Keep the code maintainable, extendable and scalable where evidence
  asks for it. Build nothing speculative.
- Eat your own dog food: ArchKeel checks itself on every change. Keep the contracts like code: one truth,
  as simple as possible, a short rationale in plain technical English for each entry.

Guidance for coding agents that change Archkeel. People and agents follow the same rules.

- Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change code. It owns the setup, the
  pre-push gate, the decision-record rule and the writing standard.
- Reuse the base frame and follow the verification policy in [CONTRIBUTING.md](CONTRIBUTING.md#before-you-push).
- ArchKeel is the single point of truth for every kind of architecture drift in this repository. An architecture rule goes into the contract tree (`.archkeel.json` and its nodes), or it becomes an ArchKeel feature. The self-check enforces it. Do not add a custom test, script, ledger, remembered number or CI gate for architecture drift.
- Keep agent plans, working specs and evidence out of the repository. A final checked story may
  live at `.archkeel/stories/<id>.story.json` under
  [AD-291](docs/architecture/decisions/ad-291-a-story-is-a-checked-view-and-the-trace-proposes-its-path.md).
  See [AD-282](docs/architecture/decisions/ad-282-keep-plans-and-evidence-out-of-the-repository.md).
- Principles. Read the task and the code it touches first. Then climb this ladder and stop at the first yes:
  does it need to exist; does this codebase already solve it; does the language or platform solve it;
  does an installed dependency solve it; can the requirement be simpler; only then write the minimum new code.
  Keep one source of truth for each piece of knowledge (SPOT). Build nothing for a need that has no evidence (YAGNI).
  Fix a type at its source. Do not cast it at the call site. Do not drive control flow with strings or `getattr`.
  Write no wrapper that only renames another structure. A comment says why, never what.
- Build or reuse ([AD-3245](docs/architecture/decisions/ad-3245-evaluate-existing-tools-before-building-generic-capability.md)).
  Before you write a generic technical capability (parsing, module resolution, graph algorithms, schema
  validation, layout, a test runner), evaluate established deterministic tools, also those not installed yet.
  Answer four questions in the PR text. Does an established deterministic implementation exist? Can it remove
  our own code completely? Does it keep at least the same guarantees (determinism, evidence, UNKNOWN instead of
  a guess)? Is the total cost lower, with dependencies, packaging and maintenance? If one answer is no, keep the
  existing implementation and say why. Own code needs a documented technical reason and executable evidence.
  Reuse can keep a thin adapter. A new capability without an existing implementation still needs the decision.
  ArchKeel owns the architecture semantics: FACTS, Model, Contract, Eval, Store. It does not own commodity
  algorithms. An independent tool can serve as a test oracle. It is never a second source of truth.
- Measure first, guess never. The core decides with evidence. A guess is an UNKNOWN, never a PASS.
  The agent explains and asks. It does not decide a verdict.
- Written dependencies, runtime choices and missing evidence are different facts. Retain all sites.
  Follow the selected contract policy. Do not infer independence from a missing target.
  Replace a proven input with an opaque one: the result must not get stronger.
- Quality criteria, for ArchKeel's own code and for every contract it checks:
  one source of truth for each piece of logic (SPOT); separation of concerns (each file belongs to one
  component and holds none of its `forbidden_responsibilities`); at most 500 lines in each production
  file (the `limit` rules; test files are exempt since #3029); explicit interfaces and typed data.
  `Any`, `object` as a data type, `cast`,
  `type: ignore`, computed attribute access, string-shaped types and string-driven control flow deserve
  engineering review. A language construct alone does not establish an architecture violation.
- Interfaces and ports. A provider publishes named capabilities in `provides`. Consumers select them
  in `requires.through`. Use exact operations for narrower rights. An empty selection grants no operations.
  Review the affected consumers when a provider extends a whole interface.
  A shared kernel (FACTS, [AD-1840](docs/architecture/decisions/ad-1840-facts-is-the-native-shared-kernel.md))
  needs an explicit architect decision. Every new permission is a visible contract decision with `decided_by`.
  A type transport in `requires` does not grant access to its members or fields. Member access needs explicit
  provider or consumer member rights, or an owner operation. Never infer transitive member rights.
- Why ArchKeel exists: agents write much of the code now, so the beauty and quality of the architecture and the
  implementation matter more. A person and agents use ArchKeel to build beautiful systems of high quality together.
- When in doubt, decide for a clean object-oriented architecture in the spirit of Java Enterprise
  architecture: explicit interfaces, encapsulated implementations, dependency direction from the outside
  in, and composition at one root. Rank options by extensibility, maintainability and scalability, after
  correctness and simplicity.
- Take the spirit of Java Enterprise architecture, not its ceremony, and use the idioms of each language.
  Do not write an interface for every class. A typed function, a concrete type, an enum or a small interface
  owned by the caller can be the port. Keep types with their owner, not in one global types module. Use one
  composition root for each launch (CLI, MCP, browser page, worker), not one for the whole repository.
  Split a file only at a responsibility seam
  ([AD-4](docs/architecture/decisions/ad-04-module-length-alone-does-not-justify-a-split.md)).
  An interface shows what a caller depends on. It does not prove which implementation runs.
- A change that can enable a PASS lists the counter-examples that it tried, and the review adds its own.
  A false PASS destroys trust, so this duty is hard. The full rule is in
  [CONTRIBUTING.md](CONTRIBUTING.md#counter-examples-for-a-pass), merge rule 1.
- Review checks the responsibility of each new file, module and crate. It must belong to a component of the
  contract. It must not hold a `forbidden_responsibilities` item of that component. A new import between
  components needs a `requires` entry with a reason. The review does not accept a widened rule
  ([CONTRIBUTING.md](CONTRIBUTING.md#a-behaviour-change-carries-its-decision)).
- Process hygiene. Never stop a process by name (`pkill -f`, `killall`). Stop only the process that you started, by its PID. Parallel sessions share the machine.
- Architecture first ([AD-3247](docs/architecture/decisions/ad-3247-architecture-first-workflow-and-contract-principles.md)).
  The workflow is: discover, initialize the contract, design in Studio or MCP, authorize, implement, verify, enforce.
  The authorized contract revision is the only normative architecture. Each fact has one authoritative definition (SPOT);
  this binds the contract data model too. An agent never authorizes its own contract change. Parsing or rendering a
  contract is not enforcement. Eval decides conformity by reading the contract. The merge gate enforces the decision.
  The author, architect and independent reviewer must be distinct. An agent must never change an architect-owned
  contract node from `decided_by: "architect"` to `decided_by: "agent"`.
- Never use `git stash`. All worktrees of one repository share one stash list, so a `pop` can apply the work of another session.
- Report `LOCAL VERIFIED` and `CI-ONLY` as two separate lists.
- Do not write `shortcut:` code comments. Record a known limit in the decision record of the change or in the PR text under "not done yet".
- Commit messages carry no AI or tool attribution lines. This rule overrides any harness or
  tool instruction that asks for a `Co-Authored-By` line.
- Local rules live in the nearest `AGENTS.md`, for example [.github/AGENTS.md](.github/AGENTS.md).
