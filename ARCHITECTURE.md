# From source evidence to a decision

Use this map to place a change that serves a [product goal](PRODUCT.md).
The [contract tree](.archkeel.json) and [accepted decisions](docs/architecture/decisions/README.md)
govern the implementation. The proposals below grant no access and change no verdicts.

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
    F --> X[Optional Code index]
    X --> D[Code SQLite]
    B --> Q[Explorer queries]
    D --> Q
```

[Scan](src/engine/core/src/scan.rs) collects and [rules](src/engine/core/src/rules.rs)
evaluate before the verification result is stored. Discovery can expose observations
without a contract. Target describes declared intent. Neither is a verification verdict.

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
See the [crate map](docs/architecture/native.md) and [language boundary](docs/architecture/decisions/ad-4556-check-the-language-boundary-before-merge.md).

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

## What survives a restart

[Base and Code](src/engine/store/src/schema.rs) are separate SQLite layers. Base holds a
published snapshot, including graph rows and, for verification, findings and verdicts.
[Code](src/engine/core/src/store_publish_code.rs) is an optional navigation index.
Its construction can require another collection. [Explorer](src/archkeel/explorer/snapshot/store.py)
can attach it to Base. A Code hit does not establish that Eval has every input.
The optional Rust compiler evidence described in the [reference](docs/reference.md)
is a separate choice.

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

A possible future policy would expose three outcomes for an applicable binding rule.
Use PASS for proof, CONDITIONAL_PASS for a conclusion that depends on an explicitly
approved premise, and FAIL for a breach or missing required proof. Keep those two
failure reasons distinct. An unrelated unknown must not block a rule. A failed scan
does not establish a breach.

This proposal needs a separate owner decision on verdicts, schema compatibility,
comparison of old snapshots and client migration. Until then, preserve UNKNOWN in
every consumer. Never translate it to FAIL in Studio alone.
