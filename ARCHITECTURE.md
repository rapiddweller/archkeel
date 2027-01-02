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
| [Explorer](src/archkeel/explorer) and clients | Query the snapshot. [Comparison](src/archkeel/explorer/query/finding_match.py) relates findings across snapshots. Studio, CLI and MCP expose shared results without deciding rules again. |

Check the [Runner contract](src/engine/collection/runner/.archkeel.json) before moving code.
It also assigns Rust toolchain work, receipts and manifest entry points to Runner today.
Distinguish running a tool from interpreting its output. If interpretation must move,
change the owning contract through review. A language name alone does not establish a leak.
See the [crate map](docs/architecture/native.md) and [language boundary](docs/architecture/decisions/ad-4556-check-the-language-boundary-before-merge.md).

## What survives a restart

[Base and Code](src/engine/store/src/schema.rs) are separate SQLite layers. Base holds a
published snapshot, including graph rows and, for verification, findings and verdicts.
[Code](src/engine/core/src/store_publish_code.rs) is an optional navigation index.
Its construction can require another collection. [Explorer](src/archkeel/explorer/snapshot/store.py)
can attach it to Base. A Code hit does not establish that Eval has every input.
The optional Rust compiler evidence described in the [reference](docs/reference.md)
is a separate choice.

[Cache identity](src/engine/core/src/store_identity_policy.rs) distinguishes evidence
inputs from decision inputs. An unchanged decision can reuse a published result after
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

## Proposed target for review

### Reuse evidence for a new contract

Preserve validated observations before publication drops information needed by a rule.
Start with per-file measurements, identity, selection coverage, unreadable files and
listing errors. A rule ID alone cannot identify a measurement across contract edits.
This requirement leaves the physical layout open. It does not require a third database,
a stored AST or a disk round trip on a fresh scan.

- For a pinned snapshot, validate provenance, format, input scope and capabilities.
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
