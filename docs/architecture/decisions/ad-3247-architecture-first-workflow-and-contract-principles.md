# AD-3247: Architecture-first workflow and contract principles

**Status.** Accepted (owner decision of 2026-12-06). It states the product goal and the rules for the contract data
model. It replaces no earlier decision yet. Each later change that supersedes a decision names it in its own record.
Amended on 25 December 2026 (owner decision): the lead agent authorizes contract entries with `decided_by: "agent"`
after an independent review, but never as their author. Entries with `decided_by: "architect"` stay with the owner.
[Who decides](../../../AGENTS.md#who-decides) has the full list.

**Goal.** A person and an agent define a software architecture together. ArchKeel enforces it deterministically.
Studio is the work surface. It is not the product goal.

**Workflow.** Discover, initialize the contract, design in Studio or MCP, authorize, implement, verify, enforce.
Discovery, drafts, agent proposals and diagrams are no approval. The authorized, versioned target contract in the
repository is the only normative architecture. Studio, CLI and MCP use one contract implementation.

**Principles for the contract data model.** SPOT, KISS, DRY, SoC and YAGNI apply to it, to the product architecture
and to the development process.
1. Ownership. The directory structure decides components and code ownership. A directory with `.archkeel.json` is
   a component. A directory without it is not. A file belongs to the nearest parent contract. A child component
   limits the ownership of its parent. Code without a clear owner is explicitly unassigned. `scan.roots` is the
   measuring area. It is not a second ownership. Language package identities come from the sources and project metadata.
2. Content. The contract holds identity, responsibilities, relevant forbidden responsibilities, provided and
   required interfaces, allowed dependencies and rules. It holds no containment, parent or path. An interface and
   a data type are defined once, at the owner. Others refer to them. A return type that describes its errors needs no
   second error list. Presentation holds layout only. It changes no relation, permission or verdict.
3. Three statements stay apart: may use (a grant), needs by design (a required interface) and uses provably
   (a measurement). The first two belong to the contract. The third belongs to measurement. A required interface
   creates no grant. A need without a grant is a visible contradiction. A draft can show it. An authorized contract
   that goes to verification cannot accept it silently. `requires` and `through` resolve to declared interfaces
   and operations.
4. Not stored: call graphs, inventories, measurements, findings, verdicts, diagrams, copies of source information.
5. One grammar is the authority. The input schema is generated from it. Structural and semantic checks are
   separate jobs.
6. A field leaves the contract only after its consumers, its meaning and the affected decision records are known.

**Authorization.** The agent designs and edits. It never authorizes its own change. An authorization binds to one
contract revision and to a human decision that can be proved independently. A string such as `architect` is no proof.
The approval of the contract differs from the approval of a runtime window. Studio and MCP use the same typed
operations and the same writer. The writer checks the expected revision inside the write, and checks paths and
symlinks. No claim of atomicity or of safety against foreign processes without evidence.

**Enforcement.** Parsing or rendering is not enforcement. Eval alone decides conformity. The merge gate enforces
that decision. Directory nodes must be read by Model and Eval before a rule on them counts as enforced. The old flat grammar leaves productive use after a proved cutover.

**Delivery.** Close running work before new work. Do not open parallel implementations of one Studio. A draft can
carry known open problems. State each result for the commit that produced it.

**Interface architecture.** Keep public interfaces small, explicit and stable. Each capability sits behind one
authoritative interface. Each public operation has a purpose and a consumer. Internal details stay private. Parameters,
return types and errors are typed. A shared data type is defined once. Access goes only through declared and
authorized interfaces. Add no wrapper, adapter or transformation without a technical need, and no interface for a
hypothetical consumer. Public symbols, observed usage and authorized public interfaces are three different things.
Before an interface changes, examine its real consumers, the data it exchanges and the alternatives. Merge redundant
interfaces. Remove an unused interface when the evidence allows it. Do not merge unrelated responsibilities to
reduce the count. ArchKeel detects unauthorized access, interface changes and broken data contracts inside its
supported scope. It reports missing evidence as UNKNOWN, rejects an unsupported rule and never reports an
unsupported check as PASS. These rules apply to ArchKeel itself.

**Acceptance conditions.**
- Studio: one React application, one UML renderer, one authority for shared application state, one Architecture
  Client, no replaced legacy implementation, no generated JavaScript in Git, no duplicate semantic projection.
- Interfaces: clear boundaries, small purposeful public interfaces, explicit permitted dependencies, typed data
  exchange, no redundant interface or data model, no access to internals, no needless wrapper.
- Contract: one authoritative model, no redundant field or definition, unique ownership of interfaces and data types,
  explicit communication rules, no unauthorized contract change, no unsupported enforcement claim.
- Evidence is actual code and deterministic checks. Each enforced rule has a valid example and a violation, and the
  violation is detected for the correct reason. The owner approves the contract design before its implementation
  continues. Do not report an architecture acceptance before this evidence exists.
- A proposed architecture is never presented as the implemented one. Show the current and the target architecture
  and name redundant interfaces, unneeded dependencies and removable code.

**Lead agent.** The lead agent owns the development process and the integration of the authorized architecture. It
keeps the milestone and the task dependencies, defines responsibilities and interfaces before implementation,
assigns each task to the right component owner, coordinates shared data types, builds and tests, reviews the
evidence of subagents, integrates compatible changes, corrects deviations and reports decisions, results and open
problems to the owner. It is no additional implementer for a task that a subagent owns. It delegates no
architecture authority: subagents propose, only the owner authorizes a change of the target architecture.

**Delegation.** Organize subagents by responsibility, not by the number of available agents. Work in parallel only
when the responsibilities are independent and the write scopes do not overlap. Before a delegation, identify the
problem in the real implementation, the responsible component, the existing interfaces and their consumers, the
expected result and its evidence, and the permitted changes and dependencies. Assign one implementation owner. Never
assign competing solutions for one responsibility. When tasks change a shared interface, one interface owner
coordinates the producer and its consumers first. Subagents create no independent data model, compatibility layer or
alternative implementation to finish an isolated task. Each uses its own worktree and an explicit write scope.

**Subagent assignment.** Write it in ASD-STE100 style: short sentences, consistent terms, one meaning for each
instruction, no repeated requirement. Give only the context the task needs and refer to the decisions and files. Use
these parts: objective (one result and its link to the milestone); input (repository, branch, base commit, applicable
contract, decisions, files, interfaces, data types); responsibility (owning component, write scope, affected
consumers); requirements (behavior, inputs, outputs, errors, tools and types to reuse); constraints (no new public
interface, dependency, data model or abstraction without a shown need, no change of authorized rules, AD-3245 and
this record apply); acceptance criteria (executable checks, with a valid example and a violation for each rule);
deliverables (exact commit, changed and removed files, interface and type changes, test commands and results, limits,
blockers); stop condition (stop when the criteria are met or when the task needs an unauthorized change, report it,
do not widen the task).

**Review and integration.** Implementation and independent review stay separate. Before integration verify: the
change solves the assigned problem, the component has the right responsibility, public interfaces stay small and
consistent, no capability is duplicated, no needless dependency appears, information and evidence are kept, and the
tests check the required behavior. Passing tests are not enough: check the real callers and the real data exchange,
and compare with the authorized contract. Use deterministic tools for imports, dependencies, public symbols, data
types, diffs and test results. Critical architecture changes get an independent reviewer who receives the decisions
and the exact commit, and no earlier favorable verdict. Check the integrated implementation: a pass in an isolated
worktree does not prove a correct integration. Reuse valid evidence and repeat only the checks that a change affects.

**Progress control.** The current milestone and the active assignments live in the project status mechanism of
`docs/roadmap.md`, the live issue backlog. This record holds only permanent requirements. Every 20 minutes, when the
environment supports it, the lead: reads this record and the milestone; reads the active assignments and the
available results; compares the work with the objective; names deviations, duplicate work and needless complexity;
corrects the affected subagents; stops work outside the approved scope; and asks the owner when a correction changes
the authorized architecture. Judge progress by evidence, not activity. Check seven properties: process, ownership,
interfaces, decision authority, information integrity, extensibility, simplicity. Watch new public interfaces,
dependencies, data models, wrappers and abstractions. A correction names the deviation, its evidence, the required
change and the acceptance criteria. It does not resend this record. Do not repeat a finished check unless a change
invalidates its evidence. Start no new package. Stop no unrelated process. Report only new results, confirmed
deviations, blockers and needed owner decisions. If the environment cannot do periodic or subagent control, say so
and do not claim it. Stop the periodic control when the milestone is complete.

**Stop condition.** Stop contract implementation at the approval boundary. Present the three milestone deliverables.

**Success.** A person and an agent define an architecture together and verify the implementation against an
authorized contract. Each component has one responsibility, each interface one purpose, each fact one authoritative
definition. The agent implements inside the authorized architecture and cannot change its rules without approval.
ArchKeel detects violations, Eval determines conformity and the gate enforces the result. The architecture stays
simple, understandable and maintainable.

**Consequences.** Review checks a contract change against these rules. This record is the single source for them.
`AGENTS.md` only points to it.
