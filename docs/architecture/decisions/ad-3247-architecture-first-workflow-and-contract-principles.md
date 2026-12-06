# AD-3247: Architecture-first workflow and contract principles

**Status.** Accepted (owner decision of 2026-12-06). It states the product goal and the rules for the contract data
model. It replaces no earlier decision yet. Each later change that supersedes a decision names it in its own record.

**Goal.** A person and an agent define a software architecture together. ArchKeel enforces it deterministically.
Studio is the work surface. It is not the product goal.

**Workflow.** Discover, initialize the contract, design in Studio or MCP, authorize, implement, verify, enforce.
Discovery, drafts, agent proposals and diagrams are no approval. The authorized, versioned target contract in the
repository is the only normative architecture. Studio, CLI and MCP use one contract implementation.

**Principles for the contract data model.** SPOT, KISS, DRY, SoC and YAGNI apply to it.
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

**Progress control.** The current milestone lives in the project status mechanism of `docs/roadmap.md`, the live
issue backlog. This record holds only permanent requirements. The lead reviews this record and the milestone every
20 minutes when the environment supports periodic control. If it does not, the lead says so and does not claim it.
Each review: read the directive and the milestone, read the status of the active subagents, compare their work with
the objective, name deviations, duplicate work and needless complexity, correct the instructions of the affected
subagents, stop work outside the approved scope, and ask the owner when a correction changes the architecture.
Judge progress by evidence, not activity. Check seven properties: process, ownership, interfaces, decision
authority, information integrity, extensibility, simplicity. Watch new public interfaces, dependencies, data models,
wrappers and abstractions. Do not repeat a finished check unless a change invalidates its evidence. Start no new
package. Stop no unrelated process. Report only new results, confirmed deviations, blockers and needed decisions.
Stop the periodic control when the milestone is complete.

**Stop condition.** Stop contract implementation at the approval boundary. Present the three milestone deliverables.

**Success.** A person and an agent define an architecture together and verify the implementation against an
authorized contract. Each component has one responsibility, each interface one purpose, each fact one authoritative
definition. The agent implements inside the authorized architecture and cannot change its rules without approval.
ArchKeel detects violations, Eval determines conformity and the gate enforces the result. The architecture stays
simple, understandable and maintainable.

**Consequences.** Review checks a contract change against these rules. This record is the single source for them.
`AGENTS.md` only points to it.
