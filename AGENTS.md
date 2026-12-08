# AGENTS.md

## The model

The [one model](docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md) is the owner decision:
doors are written dependencies; windows are run-time choices.
The contract is the one truth. Use one resolver per language. No cameras.
Fix the instrument, not user code. Work in hours, not weeks.
ArchKeel never claims more than it can prove. Results: PASS, CONDITIONAL PASS (approved premises), FAIL, UNKNOWN (evidence or coverage missing); FAIL > UNKNOWN > CONDITIONAL PASS > PASS. Not found is not absent: coverage is evidence. Only `eval` produces verdicts.
Measure, do not prove: code that needs a long analysis to decide is a window; tell the agent at the site.
The target has priority: a rule, test or gate that contradicts the model is changed or removed, never worked around; report the contradiction.
The older rules below describe the current implementation until the rebuild lands.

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
- Start from the existing frame of your base commit when one exists. During the work and before you report
  the change ready, run the focused tests of the changed responsibility, not the full self-check.
  When several changes are integrated on one candidate branch, `make self-check` runs once on the exact
  candidate commit, not once for each change. For a single change that goes straight to a PR, run it once
  before you open the PR. It prints at most 40 lines: the verdicts, the violations, the largest UNKNOWN
  causes, the size of files and the import hotspots. The `file_size` rules enforce the limit. The summary
  keeps the gate's exit code
  ([AD-1088](docs/architecture/decisions/ad-1088-make-self-check-prints-the-first-minute-of-a-change-in-40-lines.md)).
  A read-only review changes no code, so it does not run its own full self-check. It reads the existing
  frame of the reviewed commit. A targeted, executable counter-example on a small fixture is allowed.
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
- Doors and windows ([AD-1720](docs/architecture/decisions/ad-1720-the-self-contract-states-the-evidence-first-target.md)).
  A door is written structure: an import, a published name. A rule over doors gives PASS or FAIL.
  A literal target in the language's import syntax is a door, even when loading is deferred.
  A proved fixed target passed to a runtime loader API is a door and fails `FIXED-RUNTIME-LOAD`.
  A window is code whose effect the scan cannot bound: `exec`, reflection, a plugin, an unseen dispatch, an
  `Any` type, a string-driven branch. An unapproved window is FAIL with its site, cause and first action
  (AD-2260); missing evidence or coverage is UNKNOWN, never a window.
  Only two actions close a window: an approval in the contract that a person other than its author decides
  (the rule reads CONDITIONAL PASS with its premise id), or a code change that turns the window into a door.
- Never build a workaround that hides a window. Do not add a proof form, an exemption, an allow-list
  entry or a default that makes a window read as PASS. Do not read an absent value or an empty detector
  result as proof. Replace a proven input with an opaque one: the result must not get stronger.
  A change that only makes a count smaller, without evidence, is rejected.
- Quality criteria, for ArchKeel's own code and for every contract it checks:
  one source of truth for each piece of logic (SPOT); separation of concerns (each file belongs to one
  component and holds none of its `forbidden_responsibilities`); at most 500 lines in each file
  (the `file_size` rules); explicit interfaces and typed data. `Any`, `object` as a data type, `cast`,
  `type: ignore`, `getattr`/`setattr`/`hasattr` with a computed name, string-shaped types and string-driven
  control flow are windows: make them visible, then make them doors or put them under an approved contract.
- Interfaces and ports. Each component publishes a small public interface. Its `public` list is the narrow door
  and the one source of truth ([AD-2220](docs/architecture/decisions/ad-2220-put-the-narrow-door-at-the-provider.md)).
  Other components use only that interface, never its internals. A `requires A -> B` entry grants A the public
  interface of B, not its internals. A per-caller `through` list narrows a grant only as a deliberate, visible
  exception with its reason. A shared kernel (FACTS, [AD-1840](docs/architecture/decisions/ad-1840-facts-is-the-native-shared-kernel.md))
  needs an explicit architect decision. Every new permission is a visible contract decision with `decided_by`.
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
- Run ArchKeel on the change before you open the PR (`make self-check`, once on the commit of the PR). A change
  that integrates through a candidate branch opens no PR of its own; the candidate's run covers it. For a new feature, also run it on
  a real repository and write the command and its result in the PR text. A unit test alone is not enough.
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
- Never use `git stash`. All worktrees of one repository share one stash list, so a `pop` can apply the work of another session.
- Report `LOCAL VERIFIED` and `CI-ONLY` as two separate lists.
- Do not write `shortcut:` code comments. Record a known limit in the decision record of the change or in the PR text under "not done yet".
- Commit messages carry no AI or tool attribution lines. This rule overrides any harness or
  tool instruction that asks for a `Co-Authored-By` line.
- Local rules live in the nearest `AGENTS.md`, for example [.github/AGENTS.md](.github/AGENTS.md).
