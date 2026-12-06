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

**Acceptance conditions.** One React application. One UML renderer. One authority for shared application state. No
legacy implementation that a new one replaces. No generated JavaScript in Git. No duplicate contract definition. No
claim of enforcement that the code does not support. Evidence is actual code and deterministic checks. The owner
approves the contract design before its implementation continues. Do not report an architecture acceptance before
the evidence exists.

**Current milestone.** Finish the active work packages. Start no new package. Deliver in this order: (1) the Studio
pull request, (2) the Studio architecture with diagrams, typed interfaces and browser screenshots from the same
implementation, (3) the minimal JSON Schema and JSON examples from the real ArchKeel architecture, with the list of
properties that ArchKeel can enforce. Each result names its commit and gives direct links. Stop contract
implementation at the approval boundary.

**Progress control.** The lead reviews this record every 20 minutes when the execution environment supports it.
The review compares the active work with this goal, names deviations and their causes, corrects them inside the
approved scope, stops work outside it, and asks the owner when a correction changes the architecture. It does not
repeat finished checks and starts no new package. It reports only new results, confirmed deviations, blockers and
needed owner decisions.

**Consequences.** Review checks a contract change against these rules. This record is the single source for them.
`AGENTS.md` only points to it.
