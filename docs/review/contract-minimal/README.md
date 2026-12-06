# Review: minimal architecture contract (decisions A to D)

**REVIEW ONLY. Not for merge.** PR #2473 is closed by the owner; the review evidence stays on this branch (`review/contract-minimal`). This folder is a review artifact. AD-282 keeps working specs out of `main`. The draft PR exists so the owner can read, comment and link. Close it after the review.

Labels used in every file:

- **FACT**: file:line or command output (reproducible).
- **HYPOTHESIS**: my reading or a design that is not built.
- **NOT VERIFIED**: not proven.
- **Fixture vs real**: `fixtures/archkeel-target/` is a FIXTURE (not on `release/5.0`). `native/architecture-contract.json` and the three other flat contracts are REAL. Everything under `examples/` is PROPOSED text that I wrote, using the real structure of this repository (crates as components).
- **Core accepts today (proved)** means: the prebuilt `archkeel-core`, operation `contract_v2`, returned `completed`. **Proposed** means: valid against `contract.schema.json` only, Core refuses it.

Base of the facts: integration commit `a2deb2e0b` (`lead/react-studio-int`). The PR base is `release/5.0`. `native/contract/**` and `native/core/src/contract_operation.rs` are identical on both. The integration branch is 78 commits ahead, so other line numbers can differ.

## Files (revision 6)

Status words in every file: implemented / verified / proposed / blocked. **Read first: `PROPOSAL-FOR-APPROVAL.md`.**

| File | Content |
|---|---|
| `PROPOSAL-FOR-APPROVAL.md` | The ask: final field inventory, validated JSON for Root, Core, Eval, Report, the Studio example, guarantees and limits, the decision lists A to D |
| `GRAMMAR-FREEZE.md`, `FREEZE-HASHES.txt` | The grammar freeze statement for explicit owner approval: marker, hashed files, what changes only by a recorded decision |
| `IMPLEMENTATION-PLAN.md` | Nine bounded code slices (S1 to S9) and five owner-authorization slices (O1 to O5); the production gaps in one list |
| `MAP-PAGE.md` | The real `fetchMapPage` in the corrected grammar: example `examples/map-page/`, field-by-field source quotes, nullable versus absent (`omittable`), error model, SPOT, acceptance cases, exports versus provided interface, assumed TypeScript evidence |
| `RECONCILIATION.md` | The independent review (nine points, G1 to G9), the 13 stale statements, the doubted findings, the migration rule, the owner qualifications and where each is answered |
| `CONTRACT-MINIMAL.md` | The grammar of marker 6: field inventory, bindings, access semantics of a grant, the minimum for a type, two identities, tests |
| `SCHEMA-AUTHORITY.md` | One Rust definition per constraint; parity table against today's parser |
| `contract.schema.json` | Input schema, **generated** from the Rust grammar types in `evidence/grammar-v6/`, with today's typed rule and declaration definitions spliced in |
| `INTERFACE-INVENTORY.md` | The Eval reference case: current API, consumers, section 7 = the Eval types that `core` and `report` touch, with the code line of each read |
| `ENFORCEMENT-MATRIX.md` | What the code does with each property. **Model and Eval do not read directory nodes today.** |
| `FINDINGS-RECONCILED.md` | 20 historical findings with controls; statuses lowered where only a text search or an inventory existed |
| `REMAINING-DECISIONS.md` | The 22 open items in groups A (grammar), B (component architecture), C (implementation and migration), D (production authorization) |
| `AUTHORIZATION.md` | Required trust conditions C1 to C7; the two identities (section 4b); writer checklist; conflicting ADs |
| `FIELD-COMPARISON.md` | Old versus proposed, per field |
| `OWNERSHIP.md`, `SYSTEM-REVIEW.md` | Directory ownership on the real tree; the Rust core from the outside in (unchanged in revision 4 except where the files above correct them) |
| `examples/minimal`, `examples/studio` | Valid trees and violations of marker 6 (results in `examples/RESULTS.json`, Core run in `examples/CORE-PROOF.json`). `examples/slice`, `examples/slice-studio` are the small trees of the proposal |
| `examples/today-accepted`, `ext-*`, `bad-*`, `PROOF.json` | Marker-5 Core runs of revision 1. **Evidence only**: they show what Core accepted then, not the proposal |
| `evidence/` | `grammar-v6/`, `generated-v6.json`, `node-existing.json`, `parity.json`, `parity-table.md`, `parity-extra.json`, `compat-check.json`, `spot-check.md`, `map-page-fields.md`, `sigcheck.md` (every example signature against the real source, qualified identities, GAP rule, negative controls), `eval-methods.json`, `public-forms.json`, `layout-digest.json`, `schema-diff.txt`, `report-reads.json`, `controls/`, batteries, inventories, `scripts/` |

## Warning for the example folders

The `examples/**/.archkeel.json` files are real node files by name. If a root `.archkeel.json` is ever added to this repository, a directory reader would mount them. Do not merge this folder.

## Reproduce (from the repository root; paths are those of the author's machine)

```text
cd docs/review/contract-minimal/evidence/grammar-v6 && CARGO_TARGET_DIR=<scratch> cargo build --offline --release
<scratch>/release/grammar-v6 schema > ../generated-v6.json ; <scratch>/release/grammar-v6 nodeschema > ../node-existing.json
python3 evidence/scripts/build_schema_v6.py evidence/generated-v6.json evidence/node-existing.json contract.schema.json
GRAMMAR_CHECK=<scratch>/release/grammar-v6 uv run --locked python evidence/scripts/make_minimal_v6.py docs/review/contract-minimal
GRAMMAR_CHECK=<…> uv run --locked python evidence/scripts/parity.py docs/review/contract-minimal <Core binary> <repo root>
GRAMMAR_CHECK=<…> uv run --locked python evidence/scripts/public_forms.py docs/review/contract-minimal <repo root>
uv run --locked python evidence/scripts/core_run.py docs/review/contract-minimal ; uv run --locked python evidence/scripts/layout_digest.py docs/review/contract-minimal
node evidence/scripts/ajv_check.mjs docs/review/contract-minimal      # ajv 8 beside it (scratch)
python3 evidence/scripts/gen_methods.py <archkeel_eval.json> evidence/eval-methods.json   # before make_minimal_v6.py
python3 evidence/scripts/sigcheck.py docs/review/contract-minimal <archkeel_eval.json from cargo rustdoc> <repo root> docs/review/contract-minimal/evidence/sigcheck
python3 evidence/scripts/report_reads.py evidence/report-reads.json ; python3 evidence/scripts/eval_types_table.py
python3 evidence/scripts/model_items.py <archkeel_model.json from cargo rustdoc --document-private-items> evidence/controls/model-private-items.json
```

The scripts import a small harness from the earlier review (`harness.py`) and use absolute paths for the Core binary and the integration checkout. Change `CORE`, `N` in `report_reads.py` and the `sys.path` lines before use. NOT VERIFIED: that they run unchanged on another machine.
