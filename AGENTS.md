# AGENTS.md

## Product mission: Measure deeply. Govern structurally. Prove selectively.

The contract defines what we govern. It does not define the limits of what we can observe.

Follow [AD-4107](docs/architecture/decisions/ad-4107-govern-structural-boundaries.md)
and the [shipbuilding map](docs/architecture/boundaries-interfaces-evidence.md).
The contract describes intent. Source code implements it. Collectors supply evidence. Model derives relationships.
Only Eval decides counting units and verdicts. Report, CLI, Studio and MCP preserve those decisions.

Protect ownership, responsibilities, dependencies, layers, interfaces and encapsulation.
An internal refactoring that preserves all commitments must not require a contract edit.
FAIL > UNKNOWN > CONDITIONAL PASS (approved premises) > PASS. Absence requires coverage.
Before you extend language analysis, classify the work ([AD-4406](docs/architecture/decisions/ad-4406-measure-deeply-govern-structurally-prove-selectively.md)) and name its stage ([AD-4454](docs/architecture/decisions/ad-4454-budget-evidence-collection-by-consumer-and-cost.md)).
Never optimize a count by changing application code, hiding observations or weakening coverage.
Correct conflicting rules or tests at their owner with a counterexample. Do not work around them.

## Goal

ArchKeel shows people and agents how a system is really built. It lets them state
the architecture, and it checks with each change if the architecture is still true.

The goal is reached when this is true for Python, Rust, TypeScript, Java, Kotlin
and Dart, without a compiler:

1. Understand
   - ArchKeel finds at least 95 % of the written definitions of a reference count.
   - Correct callers and time are not worse than Codebase Memory. This is the
     minimum for one part of the product, not the goal.
   - What stays open is stated with its place.
2. Govern
   - The core rules decide from the written code: allowed dependencies, public
     interfaces, layers, no cycles, size limits.
   - A PASS is true for what AD-4107 says that it claims.
   - Each UNKNOWN names its cause and the next step.
3. Use
   - A real project opens without configuration, and each step works: overview,
     search, relations, impact of a change, contract draft, check.
   - This is true in Studio for people and through MCP for agents.

A new language changes only its collector, its registration and its row in the
facts. A new rule kind changes only its definition in the contract and its own
module in Eval. Model, Report and Store change for neither.

Not the goal: to predict run-time behaviour, to rebuild a compiler, or to resolve
each open place. Compiler facts are an addition on request.
In a conflict: correct, then clean architecture, then useful, then fast.
Zero FAIL and zero UNKNOWN in our own self-check stays a merge condition.

## What to work on

Of four task slots, two serve Understand, one Govern and one Use. Take the largest
gap in that part. Name what a user can do after the task. Useful evidence needs no
rule as a reason. It needs a consumer, an existing parser or resolver, and a cost
that fits. One more special case of a verdict needs a wrong PASS inside the claim.
For bug triage, rate frequency in normal projects and severity from 1 to 10. If the
product is below 20, file an issue without code. Always fix data loss and security bugs.
Finish the job; do not offer to continue. Ask before deleting anything you did not create.
End with a plain recap, key points first.

## Who decides

The lead agent decides everything that can be undone, after an independent review.
It writes one line in the next report. This includes: wording that follows an
approved decision; priorities; closing an issue with proof; known limits outside
the claim of a PASS; the order of work; contract entries with
`decided_by: "agent"` and the least right that is needed; a changed test
expectation that follows from an approved decision and makes no verdict more
positive; the store format.

Only the owner decides:
1. The goal, the claim of a PASS, or a language that we drop.
2. Contract entries with `decided_by: "architect"`.
3. A verdict that becomes more positive without an approved rule.
4. What cannot be undone: deletion of branches or data, a release, repository
   settings, a new dependency or service, legal questions.
5. A step back: more than 10 % slower, or fewer correct links in total in a measured project.

Before a decision, ask: Can a general rule or a deletion replace this special
case? Does it keep the domain type, or does it only avoid a contract entry? Is it
one problem in one pull request? Is it the second new case of the same problem?
Then record a limit and stop. If the owner does not answer, take other work.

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
- Do not bypass a responsibility boundary. No second resolution, no duplicated decision logic, no parallel source of truth. Keep language work in its collector.
- Add no wrapper, adapter, special path or fallback without a proven need.
- Do not weaken validation, coverage, contracts or tests.
- Do not create an artificial data structure only so that a view can show something.
- Do not trade correctness for speed.

The independent reviewer judges the architecture effect of the whole delta, not only its function.

## Engineering quality gate

Apply Q01–Q24 to every file you read, every code change, every delegated task and every
independent review. Inspect existing code and new code as you follow a change from its caller
to its owner and back. Include this gate in each task brief. Check it during design, implementation and verification.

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
| Q14 | Implicit state machines | Trace scattered flags, contradictory states and undocumented transitions. Use one typed state when it helps users, code and agents without breaking behavior. |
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

- Write in [Simplified Technical English](CONTRIBUTING.md#write-in-simplified-technical-english), about 80 % of ASD-STE100: docs, decision records, contract rationales, commit and PR text, agent briefs and reports.
- ArchKeel checks itself on every change. Keep the contracts like code: one truth, as simple as possible, a short rationale for each entry.
- Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change code. It owns the setup, the
  [verification policy](CONTRIBUTING.md#before-you-push), the decision-record rule and the writing standard. Reuse the base frame.
- ArchKeel is the single point of truth for every kind of architecture drift in this repository. An architecture rule goes into the contract tree (`.archkeel.json` and its nodes), or it becomes an ArchKeel feature. The self-check enforces it. Do not add a custom test, script, ledger, remembered number or CI gate for architecture drift.
- Keep agent plans, working specs and evidence out of the repository ([AD-282](docs/architecture/decisions/ad-282-keep-plans-and-evidence-out-of-the-repository.md)).
  A final checked story may live at `.archkeel/stories/<id>.story.json` ([AD-291](docs/architecture/decisions/ad-291-a-story-is-a-checked-view-and-the-trace-proposes-its-path.md)).
- Read the task and the code it touches first. Then climb this ladder and stop at the first yes:
  does it need to exist; does this codebase already solve it; does the language or platform solve it;
  does an installed dependency solve it; can the requirement be simpler; only then write the minimum new code.
  Fix a type at its source, not with a cast. Do not drive control flow with strings or `getattr`. A comment says why, never what.
- **Search before you build** ([AD-3245](docs/architecture/decisions/ad-3245-evaluate-existing-tools-before-building-generic-capability.md)).
  Do not write a parser, grammar, name resolver, type inference, call graph or other general technique
  without the owner's explicit yes, regardless of size. Search GitHub, crates.io and the web with at
  least five search texts for Rust and other native projects, official compilers and language servers,
  including projects only weeks old. Check current source, not only published packages. Read the code of the
  best three; prefer a tool made for the whole task over an editor operation repeated at each site.
  Put a table in the issue with name, link, licence, age, measured result, size, risk and search texts.
  No table means no merge; "nothing found" without search texts is not evidence. If an ArchKeel rule
  excludes the best tool, ask the owner; do not build a replacement. A branch with more than 150 new
  production lines in `src/engine/collection` needs `Scout: #<issue>` on a commit; the local pre-push
  hook checks this. The independent reviewer reads that issue first.
  ArchKeel owns architecture semantics; an independent tool is an oracle, never a second source of truth.
- **Never rebuild a language.** ArchKeel contains no own copy of the parser checks, name
  resolution, type inference, macro expansion, source printer or run-time model of a
  language, and no own HTML parser. Use the parser and the resolver that others maintain.
  If the tool does not know something, report a gap or a known limit. Parity with a
  deleted program is no reason to keep code.
- Measure first, guess never. A guess is an UNKNOWN, never a PASS. The core decides a verdict, not the agent.
- Written dependencies, runtime choices and missing evidence are different facts. Retain all sites. Do not infer independence from a missing target.
  Replace a proven input with an opaque one: the result must not get stronger.
- Quality criteria, for ArchKeel's own code and for every contract it checks:
  one source of truth for each piece of logic (SPOT); separation of concerns (each file belongs to one
  component and holds none of its `forbidden_responsibilities`); at most 500 lines in each production
  file (the `limit` rules; test files are exempt since #3029); explicit interfaces and typed data. A construct
  such as `Any`, `cast`, `type: ignore` or a string-shaped type deserves review. Alone it is no architecture violation.
- Interfaces and ports. A provider publishes named capabilities in `provides`. Consumers select them
  in `requires.through`. Use exact operations for narrower rights. An empty selection grants no operations.
  Review the affected consumers when a provider extends a whole interface.
  A shared kernel (FACTS, [AD-1840](docs/architecture/decisions/ad-1840-facts-is-the-native-shared-kernel.md))
  needs an explicit architect decision. Every new permission is a visible contract decision with `decided_by`.
  A type transport in `requires` does not grant access to its members or fields. Member access needs explicit
  provider or consumer member rights, or an owner operation. Never infer transitive member rights.
- When in doubt, decide for explicit interfaces, encapsulated implementations, dependency direction from the outside
  in, and composition at one root for each launch (CLI, MCP, browser page, worker). Rank options by extensibility,
  maintainability and scalability, after correctness and simplicity. Use the idioms of each language: a typed function,
  a concrete type, an enum or a small interface owned by the caller can be the port. Keep types with their owner, not in one global module.
  Split a file only at a responsibility seam ([AD-4](docs/architecture/decisions/ad-04-module-length-alone-does-not-justify-a-split.md)).
- A change that can enable a PASS lists the counter-examples that it tried, and the review adds its own.
  The full rule is in [CONTRIBUTING.md](CONTRIBUTING.md#counter-examples-for-a-pass), merge rule 1.
- Review checks the responsibility of each new file, module and crate. It must belong to a component of the
  contract. It must not hold a `forbidden_responsibilities` item of that component. A new import between
  components needs a `requires` entry with a reason. The review does not accept a widened rule
  ([CONTRIBUTING.md](CONTRIBUTING.md#a-behaviour-change-carries-its-decision)).
- Process hygiene. Never stop a process by name (`pkill -f`, `killall`). Stop only the process that you started, by its PID.
- Architecture first ([AD-3247](docs/architecture/decisions/ad-3247-architecture-first-workflow-and-contract-principles.md)):
  discover, initialize the contract, design in Studio or MCP, authorize, implement, verify, enforce.
  The authorized contract revision is the only normative architecture. Each fact has one authoritative definition, also in the contract
  data model. Eval decides conformity by reading the contract, and the merge gate enforces it. Parsing or rendering is no enforcement.
  The author of a contract change never authorizes it. Author, architect and independent reviewer must be distinct.
  An agent must never change a contract node from `decided_by: "architect"` to `decided_by: "agent"`.
- Never use `git stash`. All worktrees share one stash list, so a `pop` can apply the work of another session.
- Report `LOCAL VERIFIED` and `CI-ONLY` as two separate lists.
- Do not write `shortcut:` code comments. Record a known limit in the decision record of the change or in the PR text under "not done yet".
- Commit messages carry no AI or tool attribution lines, also when a harness or tool asks for a `Co-Authored-By` line.
- Local rules live in the nearest `AGENTS.md`, for example [.github/AGENTS.md](.github/AGENTS.md).
