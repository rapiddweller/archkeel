# Review: minimal architecture contract (decisions A to D)

**REVIEW ONLY. Not for merge.** This folder is a review artifact. AD-282 keeps working specs out of `main`. The draft PR exists so the owner can read, comment and link. Close it after the review.

Labels used in every file:

- **FACT**: file:line or command output (reproducible).
- **HYPOTHESIS**: my reading or a design that is not built.
- **NOT VERIFIED**: not proven.
- **Fixture vs real**: `fixtures/archkeel-target/` is a FIXTURE (not on `release/5.0`). `native/architecture-contract.json` and the three other flat contracts are REAL. Everything under `examples/` is PROPOSED text that I wrote, using the real structure of this repository (crates as components).
- **Core accepts today (proved)** means: the prebuilt `archkeel-core`, operation `contract_v2`, returned `completed`. **Proposed** means: valid against `contract.schema.json` only, Core refuses it.

Base of the facts: integration commit `a2deb2e0b` (`lead/react-studio-int`). The PR base is `release/5.0`. `native/contract/**` and `native/core/src/contract_operation.rs` are identical on both. The integration branch is 78 commits ahead, so other line numbers can differ.

## Files (revision 2: owner decisions 1 to 5)

| File | Content |
|---|---|
| `REMAINING-DECISIONS.md` | What the owner must still decide (12 items, first: may `contract` depend on `facts`) |
| `INTERFACE-INVENTORY.md` | Core to Eval, current and target: consumers, redundant symbols, exchanged types, type semantics, rules to keep |
| `CONTRACT-MINIMAL.md` | The revised minimal contract: root, `eval`, `core`, tagged lines, what Core accepts today, two separate tests, limits |
| `contract.schema.json` | Proposed INPUT schema (draft 2020-12). The `TypeShape` part is generated from the FACTS schema; the node part is hand-written until a Rust grammar exists |
| `OWNERSHIP.md` | Rule A on the real tree; examination of the flat parts; no mapping; rule A run on 4,117 real files |
| `SCHEMA-AUTHORITY.md` | Rust is the authority; build-or-reuse (AD-3245); structural vs semantic as two tests; schema diff |
| `FIELD-COMPARISON.md` | Old vs proposed, per field |
| `ENFORCEMENT-MATRIX.md` | What the code does with each property. **Model and Eval do not read directory nodes today.** What must change. |
| `AUTHORIZATION.md` | Protected Git review; what must hold (C1 to C8); revision binding; writer checklist; conflicting ADs |
| `examples/minimal/` | `valid/` (7 nodes), `violations/` (21 structural + 12 semantic), `RESULTS.json`, `CORE-PROOF.json` |
| `examples/today-accepted`, `ext-*`, `bad-*`, `PROOF.json` | Core runs from revision 1 (unchanged) |
| `evidence/` | `battery1-7.out`, `interface-inventory.json`, `ownership-example.json`, `schema-diff.txt`, `scripts/` |

## Warning for the example folders

The `examples/**/.archkeel.json` files are real node files by name. If a root `.archkeel.json` is ever added to this repository, a directory reader would mount them. Do not merge this folder.

## Reproduce (from the repository root; paths are those of the author's machine)

```text
# Core on a tree (prebuilt core, git-initialised copy of the tree)
printf '{"protocol":"archkeel-core-scan-2","mode":"contract_v2","root":"<tree>","config":"archkeel.toml","discover_root":false}' | native/target/release/archkeel-core scan
# schema checks and Core runs for the proposed examples (python jsonschema 4.25.1 from `uv run --locked`)
python3 docs/review/contract-minimal/evidence/scripts/build_schema.py . docs/review/contract-minimal/contract.schema.json
uv run --locked python docs/review/contract-minimal/evidence/scripts/make_minimal.py . docs/review/contract-minimal
uv run --locked python docs/review/contract-minimal/evidence/scripts/core_run.py docs/review/contract-minimal
```

The scripts import a small harness from the earlier review (`harness.py`) and use absolute paths for the Core binary. Change `CORE` and the `sys.path` line before use. NOT VERIFIED: that they run unchanged on another machine.
