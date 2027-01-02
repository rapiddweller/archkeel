# From source evidence to a decision

Use this map to place a change that serves a [product goal](PRODUCT.md).
The [contract tree](.archkeel.json) and [accepted decisions](docs/architecture/decisions/README.md)
govern the implementation. The proposals below grant no access and change no verdicts.

## Which document answers which question?

| Question | Authority |
| --- | --- |
| What should users be able to do? | [Product acceptance](PRODUCT.md#product-acceptance) |
| Who owns a responsibility and what may cross a boundary? | The authorized [root](.archkeel.json) and component contracts. This map explains the paths. |
| Why was a choice made? | [Decision records](docs/architecture/decisions/README.md) and the [original owner decisions](docs/architecture/native.md#owner-decisions) |
| How should an agent work? | [Agent instructions](AGENTS.md) |
| How do I test and submit a change? | [Contributing](CONTRIBUTING.md) and the [PR handoff](.github/AGENTS.md#pr-handoff) |

## How verification works today

This is the data flow on a verification cache miss. Arrows show data, not crate imports.
[Core](src/engine/core/src/store_publish.rs) coordinates lookup, execution and publication.

```mermaid
flowchart TD
    R[Runner] --> C[Collector and provider]
    C --> A[Admission]
    A --> F[Typed facts]
    R --> I[Selected file measurements]
    F --> M[Model]
    K[Contract] --> M
    K --> E[Eval]
    M --> E
    I --> E
    E --> P[Report and frame publication]
    M --> P
    P --> B[Base SQLite]
    B -->|Base index| X[Optional Code index]
    R -->|Separate Code collection on miss| X
    X --> D[Code SQLite]
    B --> Q[Explorer queries]
    D --> Q
```

[Scan](src/engine/core/src/scan.rs) collects and [rules](src/engine/core/src/rules.rs)
evaluate before the verification result is stored. Discovery can expose observations
without a contract. Target describes declared intent. Neither is a verification verdict.

Keep five kinds of information distinct. A producer observes, the authorized contract
declares intent, Model assigns ownership, and Eval judges a rule. A proposed edit
is a fifth kind. It is neither evidence nor authorization. A refused run has no new
verdict. Never replace requested verification with discovery.

## Who decides what is known?

Use the three questions in [AD-4454](docs/architecture/decisions/ad-4454-budget-evidence-collection-by-consumer-and-cost.md).
The request selects the collection stage. The contract selects what to govern.
Eval decides whether the available evidence proves a particular rule.

A collector can report a written site, a resolved declaration and a missing runtime
target together. Admission checks the reply. Model can derive a structural edge
without claiming that execution takes that edge. For a change to this path, check which sites, provider details,
resolutions, candidates and scoped gaps survive publication. Do not infer the meaning
of an absent field from a null value alone.

| What is observed | What Explore should distinguish | What verification can conclude today |
| --- | --- | --- |
| A written import (door) | Site and target | An applicable rule can allow or forbid the crossing. |
| A measured dynamic choice (window) | Known site, open runtime target | An unapproved window fails `WINDOWS-ACCEPTED`. Approval supplies a premise, never a resolved target. |
| A file could not be read | Missing coverage, no invented window | UNKNOWN if the gap can change the result and no violation is proven. |
| 101 written sites with a maximum of 100 | Lower bound, incomplete count | FAIL even if another file is unread. |

An unknown target alone establishes neither a measured window nor a rule violation.
Without an applicable contract rule, present the observation without a conformity label.
Distinguish a stage that was not requested, an unsupported capability, incomplete
collection and a complete search with zero results. Only the last establishes absence.
These distinctions describe the evidence a reader needs. They do not imply a
universal `known` column in SQLite.

### How Eval checks relevance today

Trace a rule through [scope_order.rs](src/engine/eval/src/scope_order.rs) and
[decide.rs](src/engine/eval/src/decide.rs). These checks answer different questions.

| Question | Existing owner |
| --- | --- |
| Which scan roots and authorities does this rule require? | [needed.rs](src/engine/eval/src/needed.rs) selects common requirements. Some rules have their own checks. |
| Does the scan cover those roots? | [receipts.rs](src/engine/eval/src/receipts.rs) checks coverage and rule-specific obligations. No common requirement does not mean no evidence is needed. |
| Can this gap change a fact the rule reads in this scope? | [gap_effects.rs](src/engine/eval/src/gap_effects.rs) intersects effects with the rule's read set. |
| Can the rule pass given its findings, holds and premises? | Eval retains holds alongside violations. A proved violation takes precedence. |

For a counterexample, a Rust gap outside a Python rule's scope must not block that
rule. See the [scope controls](src/engine/eval/tests/unit/evidence_scope_controls_tests.rs).
A count of gaps alone cannot predict a verdict.

## Where a change belongs

A language fact may travel through every layer that needs it. Only the responsible
collector interprets what the language provider means. For example, a query can return
a typed call candidate and its coordinates. It must not infer dispatch from a method name.

| Owner | Responsibility and limit |
| --- | --- |
| [Collectors](src/engine/collection/collectors) | Use the pinned provider. Preserve observations, source sites, diagnostics and gaps. Do not write a second resolver when the provider lacks a target. |
| [Runner and shared collection](src/engine/collection) | Bind inputs, schedule work and handle common source and wire operations. Keep language decisions out of dispatch. |
| [Admission](src/engine/admission) and [Facts](src/engine/facts) | Validate replies and carry typed observations. A valid reply can describe incomplete coverage. |
| [Contract](src/engine/contract) and [Model](src/engine/model) | Contract reads commitments. Model relates observations to owners and derives structural relationships. |
| [Eval](src/engine/eval/src/decide.rs) | Choose the counting unit, check whether the evidence suffices for the rule and decide conformity. |
| [Report](src/engine/report/src/base_store) and [Store](src/engine/store/src) | Report projects the result into rows. Store owns the SQLite schema, writes and publication safeguards. Neither repairs a missing fact. |
| [Explorer](src/archkeel/explorer) and clients | Query the snapshot. [Comparison](src/archkeel/explorer/query/comparison.py) relates findings across snapshots and delegates [ambiguous matches](src/archkeel/explorer/query/finding_match.py). Studio, CLI and MCP expose shared results without deciding rules again. |

Check the [Runner contract](src/engine/collection/runner/.archkeel.json) before moving code.
It also assigns Rust toolchain work, receipts and manifest entry points to Runner today.
Distinguish running a tool from interpreting its output. If interpretation must move,
change the owning contract through review. A language name alone does not establish a leak.
Follow the [engine](docs/architecture/native.md), [shell](docs/architecture/shell.md)
and [Studio](src/studio/architecture.md) paths to see which code owns each handoff.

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

| Example | What the contract allows |
| --- | --- |
| [Eval to Model](docs/architecture/boundaries-interfaces-evidence.md#walk-one-dependency-eval-uses-model) | Eval selects `ownership` and specific topology operations. Core selects `topology.measure_facts`. Eval does not. |
| [Core](src/engine/core/.archkeel.json) to [Eval](src/engine/eval/.archkeel.json) | `verification.evaluate_verification` and `verification.decide_run`. Eval must not read snapshots or start collection. |
| [Report](src/engine/report/.archkeel.json) to [Store](src/engine/store/.archkeel.json) | Empty `through` still allows selected types, members and the separately granted `STRIPPED_BODY_FIELDS` constant. Core selects `public.write_base_store` and `public.write_code_store`. Report has no grant to those operations. |
| [Studio API](src/studio/src/api/.archkeel.json) to [HTTP](src/archkeel/explorer/http/.archkeel.json) | The empty selection records an HTTP relationship. It projects no static import right. [MCP](src/archkeel/explorer/mcp/.archkeel.json) and HTTP both select `pages.query` from [Query](src/archkeel/explorer/query/.archkeel.json). |

### What the current rules can enforce

Use the [root rules](.archkeel.json) and the [rule catalog](docs/rules.md) for precise
scopes, supported profiles and effects. The following is a reading guide.

| Question | Existing checks | Limit |
| --- | --- | --- |
| Does each module have an owner? | The native, shell and Studio `*-ASSIGNMENT-COMPLETE` rules | Ownership of a file does not establish that its implementation belongs there. |
| May this consumer use that provider? | `REQUIRES`, `INTERFACE-BOUNDARY`, the three layer orders | Direction alone grants no operations. Preserve unresolved sites. |
| Did we create a cycle or external dependency? | `CYCLES`, `NATIVE-NO-MODULE-CYCLES`, external scope rules and completeness checks | Check the selected components and evidence. A native module rule is not a system-wide module rule. |
| Did language knowledge spread? | `NATIVE-NEUTRAL-*` forbidden dependencies and the [PR language boundary](docs/architecture/decisions/ad-4556-check-the-language-boundary-before-merge.md) | Named import restrictions cannot detect every hand-written resolver or string heuristic. Inspect provider evidence and the diff. |
| Did complexity move? | File, collector and component size limits | A passing line count cannot prove single ownership. Check what disappeared and where the remaining logic lives. |

A contract read can return projection holds. Inspect their field and capability.
They are not a count of verification failures. Only a verification run can show
which holds remain relevant to the selected rules.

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

## Compiler facts require an explicit request

Explore must work without optional compiler facts. Opening a workspace, changing
scope, expanding a node, building the Code index or finding a gap never authorizes
a project build. Request the additional Rust evidence through
[MCP, REST or CLI](docs/reference.md#request-rust-compiler-facts) for verification.
This policy does not disable ordinary language providers such as the embedded
TypeScript compiler.

The [MCP tool](src/archkeel/explorer/mcp/session.py) and [REST route](src/archkeel/explorer/http/server.py)
select the [verification publisher](src/archkeel/explorer/publish/current_store.py).
The [child environment](src/archkeel/exchange/native_scan.py) disables builds on
ordinary Explorer requests, even if the server inherited permission. The [Runner](src/engine/collection/runner/src/lib.rs)
disables compiler collection for Code. [Boundary tests](tests/test_explorer_compiler_collection.py)
check ordinary and explicit requests, denial and reuse of the authorized identity.

## What survives a restart

[Base and Code](src/engine/store/src/schema.rs) are separate SQLite layers. Base holds a
published snapshot, including graph rows and, for verification, findings and verdicts.
[Code](src/engine/core/src/store_publish_code.rs) is an optional navigation index.
Its construction can require another collection. [Explorer](src/archkeel/explorer/snapshot/store.py)
can attach it to Base. A Code hit does not establish that Eval has every input.

[The live selector](src/archkeel/explorer/publish/current_store.py) checks identities
with Core. It can select an existing store or request a build. Reading a historical
verdict answers what the earlier contract decided. Comparing two stored results
does not run a new contract.

[Cache identity](src/engine/core/src/store_identity_policy.rs) distinguishes evidence
inputs from decision inputs. The former include the source inventory, build, format,
base tools and collection policy. The latter also bind the contract revision,
provenance, window reviews and compiler identity. A matching decision can reuse a result after
identity checks. A different decision can trigger collection even when evidence identity
matches. A cache hit alone does not prove that no source files were read.

### The 137-line counterexample

At [dba51a83](https://github.com/rapiddweller/archkeel/commit/dba51a83705c1f626f68813c08b229171c844c06),
use a TypeScript scan rooted at `src` and a separate `extra/style.css` with 137 lines.
Set an enforced file limit `SIZE` on `extra/*.css` with metric `physical_lines`.
Run `archkeel-core scan --store` in verification mode with the Code index enabled.
Start a new process for each run and keep the cache.

| Maximum | Result for SIZE | Base | Code |
| --- | --- | --- | --- |
| 150 | PASS | Built | Built |
| 150 again | PASS | Hit | Hit |
| 100 | FAIL | Rebuilt with collection | Hit |
| 150 again | PASS | Hit | Hit |

Changing only the maximum kept the evidence and Code keys but changed the decision key.
A clean run at 100 also failed. The problem is the cost and feasibility of reuse.

The [file inventory](src/engine/facts/src/data/file_sizes.rs) in the
[frame](src/engine/core/src/frame_parts.rs) contained
`file_sizes.SIZE.lines["extra/style.css"] = 137`. The passing Base stored the source
path and digest. [Element metrics](src/engine/report/src/base_store/metrics.rs) did
not preserve that count for this file outside the module graph. Code marked it
`excluded/not_selected`. The failing violation can contain the value, but a replay
must also work from the passing snapshot. A digest cannot answer “more than 100 lines?”

As a control, select `src/*.ts` instead. Base retained `physical_lines.count = 3`
for `src/cart.ts`.
Lowering the limit from three to two still ran collection with the same evidence key.
There are two separate problems to solve. Some observations are lost in projection.
Even a retained measurement needs a path back to Model and Eval.

## Proposed target for review

### Align the contracts with the target

These are proposed changes to review with the code that would make them true.
Do not pre-authorize a dependency or turn a warning into a gate to describe an aspiration.

- **Runner.** [Producer selection](src/engine/collection/runner/src/producers/mod.rs)
  currently checks for Rust planning and Java declaration sharing. The collector
  should own eligibility and semantics. Keep scheduling, validation of batch sizes
  and registration in Runner. Prove equivalent evidence on a multi-part Java scan
  and Rust scans with and without compiler facts before narrowing grants.
- **Registration and Contract.** The nine `TARGET-*` rules on the reviewed base warn
  about six collector dependencies, Runner use of Language and Profile, and Contract
  use of Language. Separate registration from interpretation before removing an edge.
  A direct ban would also catch permitted wiring. Review the [UML language lookup](src/engine/contract/src/model_uml.rs)
  as vocabulary validation before classifying it as a semantic leak. Recheck each
  selector on a known forbidden import and on valid registration before enforcement.
- **Facts and Admission.** [Facts](src/engine/facts/.archkeel.json) owns pinned name
  lookup. [Admission](src/engine/admission/src/standard.rs) also groups names by
  family and intersects version lists. Preserve the difference between a name present
  in one version and in all versions. Do not add a third lookup downstream.
- **TypeScript.** The [collector mandate](src/engine/collection/collectors/typescript/.archkeel.json)
  mentions constructs. The [rule probe](docs/known-limits.md#typescript-profile)
  shows a refusal for `forbidden_construct`. Distinguish the responsibility from
  supported capability. Do not claim proof or implement a second parser to close the gap.
- **Report and Eval.** Narrow the [Report wording](src/engine/report/.archkeel.json)
  that calls it the only place that counts. Eval determines rule units. Report
  aggregates published rows. Two written accesses to the same target must keep both
  sites even when the presentation groups them.
- **Replay.** Keep Store responsible for persistence and Core for orchestration.
  Define the smallest typed read needed by a real rule before proposing any new
  grant. Do not give Eval a SQLite dependency. Test the existing [Store restrictions](src/engine/store/.archkeel.json)
  against any proposed read path.

### Give each Eval decision one owner

For `external_dependency_scope`, five sites repeat one test for a named source.
Does it match an `exact_sources` entry or fall under an `allowed_sources` entry?
[external.rs](src/engine/eval/src/external.rs) asks twice, in `Named::of` and
`dependency_scope`. [gap_effects.rs](src/engine/eval/src/gap_effects.rs),
[scope_receipt.rs](src/engine/eval/src/scope_receipt.rs) and
[written_coverage.rs](src/engine/eval/src/written_coverage.rs) use the complement
to decide which gaps, dynamic imports and unresolved sites matter.

Give that membership test one private owner in Eval. Reuse the existing
[module selection semantics](src/engine/model/src/ownership.rs). Keep missing
module identity conservative. Preserve the [full search for unauthorized imports](src/engine/eval/src/limits.rs).
With exact `a.b`, exclude `a.b.c` from the allowance. With prefix `a.b`, include
`a.b.c`. Neither allows `a.bc`. Test known imports and unresolved evidence separately.

In `gap_effects.rs`, `reads_edges_or_code` and `reads_page_loads` currently ask
the same question. Share that check. Keep the extra observed-capability test in
`reads_profile_page_loads`. These duplications are maintenance risks. They do
not by themselves demonstrate an incorrect verdict.

### Reuse evidence for a new contract

Preserve validated observations before publication drops information needed by a rule.
Start with per-file measurements, identity, selection coverage, unreadable files and
listing errors. A rule ID alone cannot identify a measurement across contract edits.
This requirement leaves the physical layout open. It does not require a third database,
a stored AST or a disk round trip on a fresh scan.

- For a pinned snapshot from a trusted publication, validate provenance, format, input scope and capabilities.
  Load the new contract and review inputs. Rebuild affected relationships and run
  the same Model and Eval as a fresh check. Keep the prior decision intact.
- For a live checkout, first establish freshness. Expanding a selector beyond stored
  coverage can require more evidence. Report exactly what is missing. Collect only
  if authorized. Never reuse an earlier PASS to fill the gap.
- Prove replay in a new process with source access and provider execution disabled.
  Compare witnesses, identities, locations, coverage, findings and verdicts with a clean
  scan at 100. Repeat with a missing count and a wider selector. Neither may silently pass.

### Keep evidence separate from policy

In Explore, show what is known or unknown **for a specific claim**. The call site can
be known while its runtime target is unknown. Show the reason and any candidates.
An empty list establishes absence only under sufficient coverage. No extra decision
service or global boolean is needed.

Today [AD-2405](docs/architecture/decisions/ad-2405-conditional-pass-is-a-fourth-result.md)
requires `FAIL > UNKNOWN > CONDITIONAL_PASS > PASS`. Under
[AD-3034](docs/architecture/decisions/ad-3034-window-approval-and-coverage-are-independent.md),
approving a runtime window does not close an independent coverage gap.

The target below applies to each **applicable binding rule**. It requires a separate
owner decision before implementation. Keep the current four outcomes in every client
until the public schema, exit codes, historical comparisons and migration are agreed.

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
