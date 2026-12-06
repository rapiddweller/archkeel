# Review: minimal architecture contract (decisions A to D)

**REVIEW ONLY. Not for merge.** This folder is a review artifact. AD-282 keeps working specs out of `main`. The draft PR exists so the owner can read, comment and link. Close it after the review.

Labels used in every file:

- **FACT**: file:line or command output (reproducible).
- **HYPOTHESIS**: my reading or a design that is not built.
- **NOT VERIFIED**: not proven.
- **Fixture vs real**: `fixtures/archkeel-target/` is a FIXTURE (not on `release/5.0`). `native/architecture-contract.json` and the three other flat contracts are REAL. Everything under `examples/` is PROPOSED text that I wrote, using the real structure of this repository (crates as components).
- **Core accepts today (proved)** means: the prebuilt `archkeel-core`, operation `contract_v2`, returned `completed`. **Proposed** means: valid against `contract.schema.json` only, Core refuses it.

Base of the facts: integration commit `a2deb2e0b` (`lead/react-studio-int`). The PR base is `release/5.0`. `native/contract/**` and `native/core/src/contract_operation.rs` are identical on both. The integration branch is 78 commits ahead, so other line numbers can differ.

## Files (revision 3)

Status words in every file: implemented / verified / proposed / blocked.

| File | Content |
|---|---|
| `SYSTEM-REVIEW.md` | The Rust core from the outside in, four levels apart; authorized vs public vs observed counts per crate; redundant exports, grants and boundaries with file:line; actual and proposed; reproducible commands |
| `FINDINGS-RECONCILED.md` | 20 historical findings (D05 to D07, D09 to D11, D15, D21, D29, D32, D33, D35 to D39, D52, D54, R02, R14) reconciled with `a2deb2e0b`: status, cause, correction, evidence; controls. Input for the lead's register |
| `REMAINING-DECISIONS.md` | Resolved decisions and 22 open ones |
| `INTERFACE-INVENTORY.md` | Eval reference case: real API, consumers, the `core -> evaluate_verification -> decide_run -> report` sequence, duties, current and proposed Mermaid diagrams, operations, what becomes private or goes |
| `CONTRACT-MINIMAL.md` | The compact declared type form, the nodes for Root, Eval, Core and Report, field table (purpose, owner, consumer, status), three tests |
| `contract.schema.json` | Input schema, **generated** by schemars from the Rust grammar types in `evidence/grammar-experiment/` |
| `OWNERSHIP.md` | Rule A on the real tree; boundaries that the Eval case needs |
| `SCHEMA-AUTHORITY.md` | Rust authority; schema diff; structural, semantic and Rust readers |
| `FIELD-COMPARISON.md` | Old vs proposed, per field |
| `ENFORCEMENT-MATRIX.md` | What the code does with each property; status per property. **Model and Eval do not read directory nodes today.** |
| `AUTHORIZATION.md` | Required trust conditions C1 to C7; revision binding; writer checklist; conflicting ADs |
| `examples/minimal/` | `valid/` (7 nodes), `violations/` (24 structural, 14 semantic), `RESULTS.json`, `CORE-PROOF.json` |
| `examples/today-accepted`, `ext-*`, `bad-*`, `PROOF.json` | Core runs from revision 1 (unchanged) |
| `evidence/` | `controls/` (product controls, Rust test log, pytest), `system-inventory.json`, `system-tables.md`, batteries, `interface-inventory.json`, `eval-deps.json`, `ownership-example.json`, `schema-diff.txt`, `generated-schema.json`, `grammar-experiment/`, `scripts/` |

## Warning for the example folders

The `examples/**/.archkeel.json` files are real node files by name. If a root `.archkeel.json` is ever added to this repository, a directory reader would mount them. Do not merge this folder.

## Reproduce (from the repository root; paths are those of the author's machine)

```text
# generate the schema from the Rust types (scratch crate, offline)
cd docs/review/contract-minimal/evidence/grammar-experiment && CARGO_TARGET_DIR=<scratch dir> cargo build --offline --release
<scratch dir>/release/grammar-experiment schema > ../generated-schema.json
python3 evidence/scripts/build_schema.py evidence/generated-schema.json contract.schema.json
# three readers and the example set
GRAMMAR_CHECK=<scratch dir>/release/grammar-experiment uv run --locked python evidence/scripts/make_minimal.py <repo root> docs/review/contract-minimal
# system review (per-crate counts): rustdoc JSON per crate, then
python3 evidence/scripts/system_inventory.py <repo root> <scratch dir> > evidence/system-inventory.json
python3 evidence/scripts/system_tables.py evidence/system-inventory.json
node evidence/scripts/ajv_check.mjs docs/review/contract-minimal      # needs ajv 8 beside it (scratch)
uv run --locked python evidence/scripts/core_run.py docs/review/contract-minimal   # prebuilt Core
```

The scripts import a small harness from the earlier review (`harness.py`) and use absolute paths for the Core binary. Change `CORE` and the `sys.path` line before use. NOT VERIFIED: that they run unchanged on another machine.
