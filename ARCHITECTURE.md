# ArchKeel target architecture

Use one body of evidence to explore the code, compare changes and verify contracts.
A developer can follow a call before a contract exists. An architect can change a
rule and evaluate it against the same recorded observations. An agent can explain
which source site, missing fact or approved premise determined the result.

Design changes toward this [product goal](PRODUCT.md). Check the
[implementation baseline and gaps](docs/evidence/architecture-baseline.md) before
assuming a capability exists. The [contract tree](.archkeel.json) and
[accepted decisions](docs/architecture/decisions/README.md) still govern permissions
and public behavior. This target grants no new access.

## Evidence flow

These diagrams describe the target. For the implemented publication order see
[verification today](docs/evidence/architecture-baseline.md#how-verification-works-today).
Arrows carry data. They grant no direct access to a module or database.

### Collect once and explore without a contract

```mermaid
flowchart TD
    R["Runner"] --> C["Collector and pinned provider"]
    C --> A["Admission"]
    A --> F["Typed observations and gaps"]
    I["File inventory and measurements"] --> F
    F --> M["Model"]
    F --> W["Core publishes via Store"]
    W --> S[("Reusable evidence")]
    W -->|When requested| N[("Code index")]
    M -->|Structure| X["Explore"]
    N -->|Navigation| X
```

Core can pass fresh evidence directly to Model and Eval in memory. Persist
observations independently of which findings appear in a report. A Code index
serves navigation and cannot substitute for the evidence required by a rule.

### Evaluate a changed contract after restart

```mermaid
flowchart TD
    S[("Recorded evidence")] --> L["Core checks identity and coverage"]
    L -->|Compatible snapshot| F["Typed observations and gaps"]
    F --> M["Model"]
    K["Versioned contract"] -->|Ownership| M
    K -->|Rules and approvals| E["Eval"]
    M -->|Relationships| E
    F -->|Measurements and coverage| E
    E --> P["Core publishes via Store"]
    P --> D[("Versioned decisions")]
    D --> V["Report and queries"]
```

Core refuses an incompatible snapshot. For a compatible snapshot, Eval decides
whether a gap matters to the selected rule. Never silently collect more evidence
or substitute a previous verdict. Compare reads both snapshots and their
decisions when available, preserving the original evidence on each side.

- **Explore** reads structural relationships, locations, candidates and gaps.
  It works without a contract, a verification run or a project build.
- **Design** separates a suggestion, an edit in the working tree and an authorized
  contract revision. Check the expected revision before writing. If the reply is
  lost, read the current revision before retrying. Preview the effects of a change
  without granting rights. See the [current write paths](docs/evidence/architecture-baseline.md#from-a-proposal-to-an-authorized-revision).
- **Compare** retains both snapshots and source locations. Distinguish NEW,
  EXISTING, MOVED, CHANGED, RESOLVED and UNCERTAIN. Ambiguous matches and lost
  coverage stay visible. Separate changes to code, contracts, coverage, engine and
  evidence availability. Six resolved findings cannot hide two new ones.
- **Verify** applies a versioned contract to evidence in scope. Only Eval decides
  conformity. The gate enforces those decisions for the authorized revision.
  Without an applicable rule there is no conformity claim.

## What survives a restart

Store preserves three kinds of data with different reuse conditions. These are
logical responsibilities. They do not prescribe a database per row in this table.

| Data | Reuse requirement |
| --- | --- |
| Observations, identity, coverage, gaps and provenance | Recover the inputs of a supported rule even when the previous evaluation passed. Check the source snapshot and provider capabilities. |
| Optional Code index | Reuse matching navigation data across contract edits. A hit proves nothing about the evidence required by a rule. |
| Decisions, findings, holds and premises | Bind to the evidence, contract revision, policy and approvals. Keep the old result when evaluating a changed contract. |

Use the input key to find candidates. Identify the published evidence by what
was actually measured, including completed stages, scope, coverage and gaps.
If one of three parts times out, a successful retry must remain distinguishable
from the partial result even with identical inputs. Keep the earlier result
readable. Pin queries and comparisons to the selected publication. A late reply
from the partial run must not replace the new selection.

Bind a decision to the approvals actually used. Test withdrawal of an approval
on the same commit and pull request. The historical reason must remain readable.
A current decision must check that the approval still applies.

Contract documents remain the authority for intent. Compiler work caches can
accelerate collection. Neither a work cache nor a Studio session is a source of
verification decisions. See [the actual SQLite files and writers](docs/evidence/architecture-baseline.md#storage-paths).

### Reuse evidence for a new contract

Preserve validated observations before publication drops information needed by a rule.
Start with per-file measurements, identity, selection coverage, unreadable files and
listing errors. A rule ID alone cannot identify a measurement across contract edits.
The existing Base and Code layers are the starting point. Add no new store
without first demonstrating which required observation they cannot preserve.

- For a pinned snapshot from a trusted publication, validate provenance, format, input scope and capabilities.
  Load the new contract and review inputs. Rebuild affected relationships and run
  the same Model and Eval as a fresh check. Keep the prior decision intact.
- For a live checkout, first establish freshness. Expanding a selector beyond stored
  coverage can require more evidence. Report exactly what is missing. Collect only
  if authorized. Never reuse an earlier PASS to fill the gap.
- Acceptance example: store a 137-line CSS measurement under a limit of 150.
  Restart with source reads and provider execution disabled. Lower only the
  maximum to 100. Require the same FAIL, location and count as a clean run.
  Remove the stored count or widen the selector beyond coverage. Neither case
  may silently pass. See the [measured gap](docs/evidence/architecture-baseline.md#the-137-line-counterexample).

## Who decides what is known?

Use the three questions in [AD-4454](docs/architecture/decisions/ad-4454-budget-evidence-collection-by-consumer-and-cost.md).
The collector records what the provider established and what it could not resolve.
Model preserves those limits in derived relationships. The request selects the collection stage. The contract selects what to govern.
Eval decides whether the available evidence proves a particular rule.

In Explore, show what is known or unknown **for a specific claim**. The call site can
be known while its runtime target is unknown. Show the reason and any candidates.
An empty list establishes absence only under sufficient coverage. No extra decision
service or global boolean is needed.

An unknown target alone establishes neither a measured window nor a rule violation.
Without an applicable contract rule, present the observation without a conformity label.
Distinguish a stage that was not requested, an unsupported capability, incomplete
collection and a complete search with zero results. Only the last establishes absence.

## Compiler facts require an explicit request

Explore must work without optional compiler facts. Opening a workspace, changing
scope, expanding a node, building the Code index or finding a gap never authorizes
a project build. Request the optional compiler evidence through
[MCP, REST or CLI](docs/reference.md#request-rust-compiler-facts) for verification.
This policy does not disable ordinary language providers such as the embedded
TypeScript compiler.

## Keep evidence separate from policy

Start with the commitment. A permission to read `Order.price` creates no duty
to read it. A rule that restricts reads to `Order.quantity` needs the relevant
access sites and enough coverage to rule out other reads. A required operation
needs evidence of its published signature. An unread file cannot establish that
the operation is missing. Do not require a separate implementation or absence
proof for every declaration.

Keep the component, item and field of an unchecked declaration. Show a design
limitation when no active rule needs it. If the field matters to a binding rule,
explain which obligation it affects. An inability to check a required commitment
must never silently remove that commitment.

The target has three outcomes for an applicable binding rule. The two FAIL reasons
require different actions. Fix a breach or obtain the missing proof. Until an owner
approves the schema, exit codes, comparison and client migration, preserve the
[current four outcomes](docs/evidence/architecture-baseline.md#current-verdict-policy).

1. State the claim, scope, evidence and coverage needed to prove or disprove it.
   Eval uses the rule's parameters and actual evidence. Never require every fact
   in a snapshot to be KNOWN.
2. Keep KNOWN and UNKNOWN attached to individual claims. A relevant unknown can
   change the conclusion. Retain unrelated gaps for Explore without blocking the rule.
3. Issue one of three outcomes. Preserve the reason, source sites, gaps and premises.

| Evidence for the rule | Target outcome | Explanation |
| --- | --- | --- |
| A counterexample proves a breach, even beside gaps | FAIL | VIOLATION. Keep the witness and any remaining gaps. |
| No breach proved, but required evidence is missing after considering approved premises | FAIL | INSUFFICIENT_EVIDENCE. Name the missing proof and how to obtain it. Do not invent a violation. |
| The proof depends on an explicitly approved, applicable premise and all other obligations hold | CONDITIONAL_PASS | Cite the premise and its scope. The underlying unknown stays unknown. |
| Sufficient proof without relying on an approval | PASS | Cite the evidence. An unused approval has no effect. |

For example, the same dynamic call can leave a file-size check decidable and a
method restriction unproved. Approving that exact window may qualify the latter
only if it covers the missing obligation. A second unread source that could
violate the restriction still blocks proof. Adding a confirmed forbidden call
changes the failure reason even when the outcome remains FAIL.

No applicable rule means no conformity claim. A refused or aborted run has no
rule verdict. Never count either as missing proof from a completed evaluation.
Compare evidence changes separately from newly proved violations. Preserve old
UNKNOWN results with the policy that produced them.
If missing evidence becomes a proved violation, report a new breach even though
both outcomes are FAIL. A missing required result blocks enforcement without
inventing a rule verdict.

## Where a change belongs

A language fact may travel through every layer that needs it. Only the responsible
collector interprets what the language provider means. For example, a query can return
a typed call candidate and its coordinates. It must not infer dispatch from a method name.

| Owner | Responsibility and limit |
| --- | --- |
| [Core](src/engine/core) | Validate identities, select fresh collection or reuse, invoke Model and Eval, coordinate publication. |
| [Runner and shared collection](src/engine/collection) | Bind inputs, schedule providers and transport replies. Keep language semantics out of dispatch. |
| [Collector](src/engine/collection/collectors) | Interpret the pinned provider's output. Preserve sites and limitations. Never implement a substitute resolver. |
| [Admission](src/engine/admission) | Validate the reply against its protocol. A valid reply can describe incomplete coverage. |
| [Facts](src/engine/facts) | Carry typed observations, provenance and uncertainty. |
| [Store](src/engine/store/src) | Own SQLite schema, reads, writes and publication safeguards. Preserve rule inputs independently of report projections. |
| [Contract](src/engine/contract) | Read intent, validate edits and expose rules and interfaces for a revision. The writer cannot authorize its changes. |
| [Model](src/engine/model) | Derive structural relationships and, where declared, ownership. Preserve unresolved alternatives. |
| [Eval](src/engine/eval/src/decide.rs) | Choose rule units, determine evidence relevance and sufficiency, decide conformity. Never initiate collection or open SQLite. |
| [Report](src/engine/report) | Project and aggregate decided results for publication. Never reconstruct facts or change the counting unit. |
| [Explorer queries](src/archkeel/explorer/query) | Serve shared snapshot views and [comparison](src/archkeel/explorer/query/comparison.py). Preserve [ambiguous matches](src/archkeel/explorer/query/finding_match.py). |
| Studio, CLI, MCP and REST | Request operations and present shared results. Never infer language meaning or reinterpret a verdict. |

## Check a boundary before coding

1. Read the current contract revision. Locate the file's component using its node,
   scope and ownership rules. Read both `responsibilities` and `forbidden_responsibilities`.
   They describe intent. They do not automatically detect an algorithm in the wrong module.
2. Check the provider's `provides` and the consumer's matching `requires`.
   Prefer the exact operation. Selecting a whole interface also selects its applicable
   member grants and can widen access when the interface grows. Review all consumers.
3. Check type transport, member access, constants and modules separately. A type
   binding alone does not grant its fields or methods. Never infer transitive member
   access. Read the [selector rules](docs/rules.md#ownership-and-dependency-decisions)
   and inspect the projected grant before assuming that an empty list denies all access.
4. Trace a permitted call and a forbidden alternative. Confirm coverage and the
   applicable rule verdict. A valid document, a declared port and a successful build
   each answer different questions. None alone proves conformity.

See [actual grants and enforcement limits](docs/evidence/architecture-baseline.md#current-interface-grants)
for worked examples before changing a contract.

## Extension tests

A new language should need only its collector, registration and capability entry.
A new rule kind should need its contract definition and its own Eval implementation.
Treat a required change in Model, Report or Store as a design question. Look for an
existing typed fact or relationship first. Do not invent missing evidence to keep
an interface unchanged.

## Check for duplicate work before adding a path

Follow one written site from the pinned provider to its consumers. Record the API
result on a minimal input, including a case the provider cannot resolve. Reuse an
existing observation before adding another traversal, resolver or cache. Keep one
owner for each derivation. A shared type can carry a target without learning how
to resolve it. A new interpretation in a collector still needs a provider check.

For example, Studio may load children lazily, preserve selection and lay out a graph.
It must not derive a subtree total from one page or resolve a call by matching labels.
Use the same scoped query for Studio and MCP. A late response from an old snapshot
must not change the current selection. These are review criteria, not claims about
every current view.

## Which document answers which question?

| Question | Authority |
| --- | --- |
| What should users be able to do? | [Product acceptance](PRODUCT.md#product-acceptance) |
| Who owns a responsibility and what may cross a boundary? | The authorized [root](.archkeel.json) and component contracts. Use the target above to choose the owner of new behavior. |
| Why was a choice made? | [Decision records](docs/architecture/decisions/README.md) and the [original owner decisions](docs/architecture/native.md#owner-decisions) |
| How should an agent work? | [Agent instructions](AGENTS.md) |
| How do I test and submit a change? | [Contributing](CONTRIBUTING.md) and the [PR handoff](.github/AGENTS.md#pr-handoff) |
