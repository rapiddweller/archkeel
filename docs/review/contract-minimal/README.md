# Review: minimal architecture contract (decisions A to D)

**REVIEW ONLY. Not for merge.** This folder is a review artifact. AD-282 keeps working specs out of `main`. The draft PR exists so the owner can read, comment and link. Close it after the review.

Labels used in every file:

- **FACT**: file:line or command output (reproducible).
- **HYPOTHESIS**: my reading or a design that is not built.
- **NOT VERIFIED**: not proven.
- **Fixture vs real**: `fixtures/archkeel-target/` is a FIXTURE (not on `release/5.0`). `native/architecture-contract.json` and the three other flat contracts are REAL. Everything under `examples/` is PROPOSED text that I wrote, using the real structure of this repository (crates as components).
- **Core accepts today (proved)** means: the prebuilt `archkeel-core`, operation `contract_v2`, returned `completed`. **Proposed** means: valid against `contract.schema.json` only, Core refuses it.

Base of the facts: integration commit `a2deb2e0b` (`lead/react-studio-int`). The PR base is `release/5.0`. `native/contract/**` and `native/core/src/contract_operation.rs` are identical on both. The integration branch is 78 commits ahead, so other line numbers can differ.

## Files

| File | Content |
|---|---|
| `CONTRACT-MINIMAL.md` | The minimal contract: root, `eval`, and the real caller `core`, every line tagged E / A / N; what Core accepts today; the "how simple in JSON" test and its limits |
| `contract.schema.json` | Proposed INPUT schema of `.archkeel.json` (draft 2020-12): two entry points, closed objects, `x-tag`, `x-semantic` |
| `OWNERSHIP.md` | Decision A on our real repository: tree, counts per owner, identity from metadata, where flat `packages` and directories disagree |
| `SCHEMA-AUTHORITY.md` | One schema, one authority: build-or-reuse (AD-3245), experiments, the 79-variant structural vs semantic table |
| `FIELD-COMPARISON.md` | Old fields vs proposed: meaning, owner, consumer, enforcement, keep / derive / drop / open, affected ADs |
| `ENFORCEMENT-MATRIX.md` | What the code does with each property. **Model and Eval do not read directory nodes today.** What must change. |
| `AUTHORIZATION.md` | Decision D: what the Git review proves, revision binding, minimal design, writer safety, conflicting ADs |
| `examples/` | `today-accepted/` (Core completed), `proposed/{positive,negative,semantic,core-subset}/`, `ext-*`, `bad-*`, `PROOF.json`, `RESULTS.json` |
| `evidence/` | Raw outputs (`battery1-5.out` = 79 variants, `battery6.out`, `battery7.out`), counts (`crate_parts.json`), scripts |

## Warning for the example folders

The `examples/**/.archkeel.json` files are real node files by name. If a root `.archkeel.json` is ever added to this repository, a directory reader would mount them. Do not merge this folder.

## Reproduce (from the repository root; paths are those of the author's machine)

```text
# Core on a tree (prebuilt core, git-initialised copy of the tree)
printf '{"protocol":"archkeel-core-scan-2","mode":"contract_v2","root":"<tree>","config":"archkeel.toml","discover_root":false}' | native/target/release/archkeel-core scan
# schema checks and Core runs for the proposed examples (python jsonschema 4.25.1 from `uv run --locked`)
uv run --locked python docs/review/contract-minimal/evidence/scripts/make_proposed.py
```

The scripts import a small harness from the earlier review (`harness.py`) and use absolute paths for the Core binary. Change `CORE` and the `sys.path` line before use. NOT VERIFIED: that they run unchanged on another machine.
