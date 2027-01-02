# Rust engine

Use the [target architecture](../../ARCHITECTURE.md) for responsibilities and the
[implementation baseline](../evidence/architecture-baseline.md) for the current data flow. This page locates the Rust implementation and its original
decisions. Use the [workspace](../../src/engine/Cargo.toml) for dependencies and the
[contract tree](../../.archkeel.json) for authority.

## Workspace crates

From `src/engine`, run `cargo metadata --locked --no-deps --format-version 1`.
Inspect each package's manifest path, dependencies and their kinds. A build or test
dependency does not by itself establish a production call. The layer order in
`LAYERS` includes Store between Eval and Report. Layer position is not a grant.

| Question | Follow this path |
| --- | --- |
| Who reads the source? | [Source](../../src/engine/collection/source) checks inputs. [Text](../../src/engine/collection/text) supplies line rules. [Wire](../../src/engine/collection/wire) handles transport. [Syntax inventory](../../src/engine/collection/syntax-inventory) binds evidence to files. |
| Who selects the language tool? | [Runner](../../src/engine/collection/runner/src/producers/mod.rs) selects registered producers. Inspect the [collector](../../src/engine/collection/collectors) and its local contract for provider decisions. [Admission](../../src/engine/admission) validates the typed reply. |
| Who grants a call? | [Contract](../../src/engine/contract/src/grammar/grants.rs) projects authorized selectors. [Model](../../src/engine/model) supplies ownership. [Eval](../../src/engine/eval/src/requires.rs) checks the crossing. |
| Who writes the result? | [Core](../../src/engine/core/src/store_publish.rs) orchestrates publication. [Report](../../src/engine/report/src/lib.rs) prepares rows. [Store](../../src/engine/store/src/store_io.rs) writes SQLite. |
| Can Code use Base? | [Code publication](../../src/engine/core/src/store_publish_code.rs) calls `read_base_index`. This joins index data for navigation. It does not reconstruct the input to Eval. |

Run the [system self-check](../../CONTRIBUTING.md#inspect-the-native-self-check) from
the repository root. Read its findings separately from the contract revision.

## Earlier architecture records

The [earlier traces, handoffs and diagrams](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#earlier-architecture-records)
describe specific revisions. In particular, older references to Store as the admission
boundary predate the current split. Keep the following decision IDs stable for the
records that cite them. These are the owner decisions for round 4 on 3 December 2026,
not a claim that every target shipped. Check later [decisions](decisions/README.md)
before applying them.

## Owner decisions

| Decision | DECIDED requirement | Structural cause |
|---|---|---|
| <a id="d1"></a>D1 | Approval, scope, premise, `unused_public` and reach decisions move from model to eval. | [U1](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u1) |
| <a id="d2"></a>D2 | Every eval check returns violations **AND** holds; no either type. | [U2](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u2) |
| <a id="d3"></a>D3 | One approval equals one operation; there is no ordinal, count or group of members in the approval, and ambiguous operations stay unapproved. | [U2](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u2) |
| <a id="d4"></a>D4 | Remove collector value-flow and closed-world proofs; a directly written literal stays a door. | [U1](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u1), [U5](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u5) |
| <a id="d5"></a>D5 | Remove `html` and `assuming` from the frame, put IDs in, link each window to its origin and component or explicit `Unknown`, mark completeness or truncation, and keep derived counts as projections. | [U2](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u2), [U3](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u3), [U4](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u4) |
| <a id="d6"></a>D6 | Client projection is lossless with no client classification; the gate reads status and run outcome, and the CLI semantic check stays a boundary check. | [U1](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u1), [U3](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u3), [U7](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u7) |
| <a id="d6-precision"></a>D6 precision | Studio and MCP consume the same information and domain query semantics; different transport and presentation adapters are allowed, and synthetic display groups never appear as real system components. | [U1](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u1), [U3](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u3), [U4](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u4) |
| <a id="d7"></a>D7 | The publisher builds topology and Explorer projections with truncation markers, clients own labels, and `model::Section` and `Rows` are removed. | [U4](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u4) |
| <a id="d8"></a>D8 | Remove Rust knowledge from core and orchestration; use closed enum registration with no plugins. | [U5](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u5) |
| <a id="d9"></a>D9 | Join system parts by type and remove `_ignored_modules` or make it a collector fact. | [U6](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u6) |
| <a id="d10"></a>D10 | Reviewer identity stays a visible premise, and make gates on the run outcome. | [U7](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u7) |
| <a id="d11"></a>D11 | Discovery runs without a contract and without a verdict; run outcome and architecture verdict are separate, “not evaluated” is not a fifth verdict, and Discovery never replaces requested Verification, which refuses without the required contract. | [U2](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u2), [U7](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u7) |
| <a id="d12"></a>D12 | Observed information, declared intent and domain assignments stay distinguishable; every published relation carries the provenance and evidence needed to interpret it, a Helm chart proves a deployment declaration rather than an executed deployment, and no communication relations are invented. | [U3](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u3), [U6](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u6) |
| <a id="d13"></a>D13 | Shared architecture does not assume every source is a programming language or every entity a module; language collectors are one group of evidence producers, with no generic adapter infrastructure or universal ontology now. | [U5](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u5) |
| <a id="d14"></a>D14 | Collection may follow the use case and needed check scope; not collected, not supported, incompletely collected and completely collected with empty result are different states, with no collect-everything. | [U2](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u2), [U3](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u3) |
| <a id="d15"></a>D15 | Agents may ask and propose contract changes; drafts are neither effective intent nor measured facts, the confirmed contract stays the one persisted source of intended architecture, and a `decided_by` string is no technical identity proof. | [U1](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u1), [U7](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/native.md#u7) |
