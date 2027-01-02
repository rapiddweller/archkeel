# Architecture implementation baseline

Read the [target architecture](../../ARCHITECTURE.md) for design guidance. This record
traces [dba51a83](https://github.com/rapiddweller/archkeel/commit/dba51a83705c1f626f68813c08b229171c844c06).
Recheck the linked code before applying a finding to a newer revision.

## How verification works today

For verification with `archkeel-core scan --store`, [Core](../../src/engine/core/src/store_publish.rs)
checks the Base identity first. A hit returns the existing Base receipt. The
diagram follows a **Base miss**. Arrows carry data, including the rows that
Report prepares for Core. Only Store writes the SQLite files.

```mermaid
flowchart TD
    R["Runner"] --> C["Collector and provider"]
    C --> A["Admission"]
    A --> F["Typed facts"]
    F --> M["Model"]
    K["Contract"] -->|Ownership| M
    K -->|Rules| E["Eval"]
    K -->|File selectors| I["File measurements"]
    M --> E
    I --> E
    E --> P["Verification frame"]
    M --> P
    P --> T["Report prepares Base rows"]
    T --> W["Core calls Store"]
    W --> B[("Base SQLite")]
```

[Core selects file measurements](../../src/engine/core/src/scan_contracts.rs)
for the current rules. It can [reuse shared measurements](../../src/engine/core/src/scan_decision.rs)
within a run. Rechecking the input inventory before publication guards against
changes during verification.

### Optional Code publication

For Discovery and Verification, a request for Code triggers a
[separate lookup](../../src/engine/core/src/store_publish_code.rs) after Base
is available. A Base hit does not imply a Code hit. Target skips this stage.

```mermaid
flowchart TD
    Q{"Matching Code index?"} -->|Hit| H["Reuse existing Code"]
    Q -->|Miss| C["Separate Code collection"]
    C --> P["Prepare Code rows"]
    B[("Base SQLite")] -->|Base index| P
    P --> W["Core calls Store"]
    W --> D[("New Code SQLite")]
    D --> X["Explorer queries"]
    H --> X
    B -->|Snapshot| X
```

[Explorer](../../src/archkeel/explorer/snapshot/store.py) can read Base alone.
It attaches a compatible Code database for navigation. Discovery exposes
observations without a contract. Target exposes declared intent. Neither
issues a verification verdict.

## From a proposal to an authorized revision

The [proposal reader](../../src/archkeel/explorer/query/proposals.py) reads
`.archkeel.draft.json`. Core ignores this file. The [first contract draft](../../src/archkeel/explorer/draft/write.py)
checks destinations before a sequence of edits and tries to roll back its own
files if a step fails. A single [Core edit](../../src/engine/core/src/contract_edit.rs)
uses the Contract writer and Runner's repository operations. After an uncertain
write, read the revision before retrying. Protected Git review authorizes the
revision. Refresh the view and verify that revision separately.

## Storage paths

The Explorer uses two SQLite **layers**. Multiple keyed files can coexist.
[Core](../../src/engine/core/src/store_publish.rs) selects the publication mode.
[Store](../../src/engine/store/src/store_io.rs) writes and publishes Base and Code.
Report prepares rows. Eval neither opens SQLite nor writes the stores.

| Path | Producer and contents | What a reader may reuse |
| --- | --- | --- |
| Contract files | [Core coordinates edits](../../src/engine/core/src/contract_edit.rs) to directory-owned `.archkeel.json` documents. | Declared intent at a revision. A cached view does not authorize an edit. |
| Rust compiler work | [Runner](../../src/engine/collection/runner/src/producers/rust/rustc_facts_preparation.rs) selects the work directory. [Receipts](../../src/engine/collection/runner/src/producers/rust/rustc_facts_analysis_cache.rs) validate compiler work. | Provider-specific work under a compatible identity. No rule verdict. |
| Base, Target mode | Core projects the contract without a source scan. | Declared structure only. No Code stage. |
| Base, Discovery mode | Core publishes observations without requiring a contract. | Observed structure without a verification verdict. |
| Base, Verification mode | On a miss Core evaluates first, rechecks inputs and publishes graph and decision rows. | The original result for the matching decision. Some inputs needed by a new rule can be absent. |
| Code, when requested | [Core](../../src/engine/core/src/store_publish_code.rs) reads the Base index and can collect again on a miss. | [Explorer](../../src/archkeel/explorer/snapshot/store.py) attaches a compatible Code database to Base for navigation. |
| Local Studio state | [Activity](../../src/archkeel/explorer/query/activity.py) records short-lived MCP connections and writer receipts. [Instance coordination](../../src/archkeel/explorer/http/instance.py) uses a separate lock. | Operational state only. It cannot establish evidence, consent or conformance. |

[The live selector](../../src/archkeel/explorer/publish/current_store.py) checks identities
with Core. It can select an existing store or request a build. Reading a historical
verdict answers what the earlier contract decided. Comparing two stored results
does not run a new contract.

[Cache identity](../../src/engine/core/src/store_identity_policy.rs) distinguishes evidence
inputs from decision inputs. The former include the source inventory, build, format,
base tools and collection policy. The latter also bind the contract revision,
provenance, [review settings](../../src/engine/core/src/store_identity.rs) and compiler
identity. The settings identify the governance mode and PR selection. A
[fresh evaluation](../../src/engine/core/src/scan_decision.rs) can fetch review data.
A [Base hit](../../src/engine/core/src/store_publish.rs) returns before that fetch.
It cannot establish that a previous approval still applies.

An input key does not identify the coverage actually obtained. A partial result
and a complete result for the same planned inputs can share a key.
[Compare](../../src/archkeel/explorer/query/comparison.py) can detect different gaps
even when both paths have the same file name. A different decision can trigger
collection even when evidence inputs match. A cache hit alone does not prove
that no source files were read.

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

The [file inventory](../../src/engine/facts/src/data/file_sizes.rs) in the
[frame](../../src/engine/core/src/frame_parts.rs) contained
`file_sizes.SIZE.lines["extra/style.css"] = 137`. The passing Base stored the source
path and digest. [Element metrics](../../src/engine/report/src/base_store/metrics.rs) did
not preserve that count for this file outside the module graph. Code marked it
`excluded/not_selected`. The failing violation can contain the value, but a replay
must also work from the passing snapshot. A digest cannot answer “more than 100 lines?”

As a control, select `src/*.ts` instead. Base retained `physical_lines.count = 3`
for `src/cart.ts`.
Lowering the limit from three to two still ran collection with the same evidence key.
There are two separate problems to solve. Some observations are lost in projection.
Even a retained measurement needs a path back to Model and Eval.

A read-only check of `snapshot_meta` in the cached CSS run found one evidence key
(`6c940c19e…`), two Base decision keys (`7d0082e05…` at 150 and `cb0d06a34…` at 100)
and one shared Code key (`d81e530b5…`). These are example prefixes from this run.
The [key fields](../../src/engine/store/src/types.rs) distinguish a navigation hit from
a reusable decision.

## Current verdict policy

Today [AD-2405](../../docs/architecture/decisions/ad-2405-conditional-pass-is-a-fourth-result.md)
requires `FAIL > UNKNOWN > CONDITIONAL_PASS > PASS`. Under
[AD-3034](../../docs/architecture/decisions/ad-3034-window-approval-and-coverage-are-independent.md),
approving a runtime window does not close an independent coverage gap.

| What is observed | What Explore should distinguish | What verification can conclude today |
| --- | --- | --- |
| A written import (door) | Site and target | An applicable rule can allow or forbid the crossing. |
| A measured dynamic choice (window) | Known site, open runtime target | An unapproved window fails `WINDOWS-ACCEPTED`. Approval supplies a premise, never a resolved target. |
| A file could not be read | Missing coverage, no invented window | UNKNOWN if the gap can change the result and no violation is proven. |
| 101 written sites with a maximum of 100 | Lower bound, incomplete count | FAIL even if another file is unread. |

### How Eval checks relevance today

Trace a rule through [scope_order.rs](../../src/engine/eval/src/scope_order.rs) and
[decide.rs](../../src/engine/eval/src/decide.rs). These checks answer different questions.

| Question | Existing owner |
| --- | --- |
| Which scan roots and authorities does this rule require? | [needed.rs](../../src/engine/eval/src/needed.rs) selects common requirements. Some rules have their own checks. |
| Does the scan cover those roots? | [receipts.rs](../../src/engine/eval/src/receipts.rs) checks coverage and rule-specific obligations. No common requirement does not mean no evidence is needed. |
| Can this gap change a fact the rule reads in this scope? | [gap_effects.rs](../../src/engine/eval/src/gap_effects.rs) intersects effects with the rule's read set. |
| Can the rule pass given its findings, holds and premises? | Eval retains holds alongside violations. A proved violation takes precedence. |

For a counterexample, a Rust gap outside a Python rule's scope must not block that
rule. See the [scope controls](../../src/engine/eval/tests/unit/evidence_scope_controls_tests.rs).
A count of gaps alone cannot predict a verdict.

## Compiler requests

The [MCP tool](../../src/archkeel/explorer/mcp/session.py) and [REST route](../../src/archkeel/explorer/http/server.py)
select the [verification publisher](../../src/archkeel/explorer/publish/current_store.py).
The [child environment](../../src/archkeel/exchange/native_scan.py) disables builds on
ordinary Explorer requests, even if the server inherited permission. The [Runner](../../src/engine/collection/runner/src/lib.rs)
disables compiler collection for Code. [Boundary tests](../../tests/test_explorer_compiler_collection.py)
check ordinary and explicit requests, denial and reuse of the authorized identity.

## Current interface grants

Check the [Runner contract](../../src/engine/collection/runner/.archkeel.json) before moving code.
It also assigns Rust toolchain work, receipts and manifest entry points to Runner today.
Distinguish running a tool from interpreting its output. If interpretation must move,
change the owning contract through review. A language name alone does not establish a leak.
Follow the [engine](../../docs/architecture/native.md), [shell](../../docs/architecture/shell.md)
and [Studio](../../src/studio/architecture.md) paths to see which code owns each handoff.

| Example | What the contract allows |
| --- | --- |
| [Eval to Model](../../docs/architecture/boundaries-interfaces-evidence.md#walk-one-dependency-eval-uses-model) | Eval selects `ownership` and specific topology operations. Core selects `topology.measure_facts`. Eval does not. |
| [Core](../../src/engine/core/.archkeel.json) to [Eval](../../src/engine/eval/.archkeel.json) | `verification.evaluate_verification` and `verification.decide_run`. Eval must not read snapshots or start collection. |
| [Report](../../src/engine/report/.archkeel.json) to [Store](../../src/engine/store/.archkeel.json) | Empty `through` still allows selected types, members and the separately granted `STRIPPED_BODY_FIELDS` constant. Core selects `public.write_base_store` and `public.write_code_store`. Report has no grant to those operations. |
| [Studio API](../../src/studio/src/api/.archkeel.json) to [HTTP](../../src/archkeel/explorer/http/.archkeel.json) | The empty selection records an HTTP relationship. It projects no static import right. [MCP](../../src/archkeel/explorer/mcp/.archkeel.json) and HTTP both select `pages.query` from [Query](../../src/archkeel/explorer/query/.archkeel.json). |

### What the current rules can enforce

Use the [root rules](../../.archkeel.json) and the [rule catalog](../../docs/rules.md) for precise
scopes, supported profiles and effects. The following is a reading guide.

| Question | Existing checks | Limit |
| --- | --- | --- |
| Does each module have an owner? | The native, shell and Studio `*-ASSIGNMENT-COMPLETE` rules | Ownership of a file does not establish that its implementation belongs there. |
| May this consumer use that provider? | `REQUIRES`, `INTERFACE-BOUNDARY`, the three layer orders | Direction alone grants no operations. Preserve unresolved sites. |
| Did we create a cycle or external dependency? | `CYCLES`, `NATIVE-NO-MODULE-CYCLES`, external scope rules and completeness checks | Check the selected components and evidence. A native module rule is not a system-wide module rule. |
| Did language knowledge spread? | `NATIVE-NEUTRAL-*` forbidden dependencies and the [PR language boundary](../../docs/architecture/decisions/ad-4556-check-the-language-boundary-before-merge.md) | Named import restrictions cannot detect every hand-written resolver or string heuristic. Inspect provider evidence and the diff. |
| Did complexity move? | File, collector and component size limits | A passing line count cannot prove single ownership. Check what disappeared and where the remaining logic lives. |

A contract read can return projection holds. Inspect their field and capability.
They are not a count of verification failures. Only a verification run can show
which holds remain relevant to the selected rules.

## Gaps against the target

### Align the contracts with the target

These are proposed changes to review with the code that would make them true.
Do not pre-authorize a dependency or turn a warning into a gate to describe an aspiration.

- **Runner.** [Producer selection](../../src/engine/collection/runner/src/producers/mod.rs)
  currently checks for Rust planning and Java declaration sharing. The collector
  should own eligibility and semantics. Keep scheduling, validation of batch sizes
  and registration in Runner. Prove equivalent evidence on a multi-part Java scan
  and Rust scans with and without compiler facts before narrowing grants.
- **Registration and Contract.** The nine `TARGET-*` rules on the reviewed base warn
  about six collector dependencies, Runner use of Language and Profile, and Contract
  use of Language. Separate registration from interpretation before removing an edge.
  A direct ban would also catch permitted wiring. Review the [UML language lookup](../../src/engine/contract/src/model_uml.rs)
  as vocabulary validation before classifying it as a semantic leak. Recheck each
  selector on a known forbidden import and on valid registration before enforcement.
- **Facts and Admission.** [Facts](../../src/engine/facts/.archkeel.json) owns pinned name
  lookup. [Admission](../../src/engine/admission/src/standard.rs) also groups names by
  family and intersects version lists. Preserve the difference between a name present
  in one version and in all versions. Do not add a third lookup downstream.
- **TypeScript.** The [collector mandate](../../src/engine/collection/collectors/typescript/.archkeel.json)
  mentions constructs. The [rule probe](../../docs/known-limits.md#typescript-profile)
  shows a refusal for `forbidden_construct`. Distinguish the responsibility from
  supported capability. Do not claim proof or implement a second parser to close the gap.
- **Report and Eval.** Narrow the [Report wording](../../src/engine/report/.archkeel.json)
  that calls it the only place that counts. Eval determines rule units. Report
  aggregates published rows. Two written accesses to the same target must keep both
  sites even when the presentation groups them.
- **Replay.** Keep Store responsible for persistence and Core for orchestration.
  Define the smallest typed read needed by a real rule before proposing any new
  grant. Do not give Eval a SQLite dependency. Test the existing [Store restrictions](../../src/engine/store/.archkeel.json)
  against any proposed read path.

### Give each Eval decision one owner

For `external_dependency_scope`, five sites repeat one test for a named source.
Does it match an `exact_sources` entry or fall under an `allowed_sources` entry?
[external.rs](../../src/engine/eval/src/external.rs) asks twice, in `Named::of` and
`dependency_scope`. [gap_effects.rs](../../src/engine/eval/src/gap_effects.rs),
[scope_receipt.rs](../../src/engine/eval/src/scope_receipt.rs) and
[written_coverage.rs](../../src/engine/eval/src/written_coverage.rs) use the complement
to decide which gaps, dynamic imports and unresolved sites matter.

Give that membership test one private owner in Eval. Reuse the existing
[module selection semantics](../../src/engine/model/src/ownership.rs). Keep missing
module identity conservative. Preserve the [full search for unauthorized imports](../../src/engine/eval/src/limits.rs).
With exact `a.b`, exclude `a.b.c` from the allowance. With prefix `a.b`, include
`a.b.c`. Neither allows `a.bc`. Test known imports and unresolved evidence separately.

In `gap_effects.rs`, `reads_edges_or_code` and `reads_page_loads` currently ask
the same question. Share that check. Keep the extra observed-capability test in
`reads_profile_page_loads`. These duplications are maintenance risks. They do
not by themselves demonstrate an incorrect verdict.
