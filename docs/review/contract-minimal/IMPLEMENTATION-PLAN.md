# IMPLEMENTATION-PLAN: bounded slices after the grammar freeze

REVIEW ONLY. Not for merge. **Nothing is implemented.** Production work starts only when the owner approves `GRAMMAR-FREEZE.md` and each slice. Sizes are my **estimates** (lines of Rust or Python including tests), not measurements; the only measured size is the scratch reader (386 lines, `evidence/grammar-v6/src/main.rs`) and today's node code (`node.rs` 223, `node_parse.rs` 135, `node_schema.rs` 428, `node_write.rs` 452, `core/src/contract_operation.rs` 229, `model/src/ownership.rs` 63, `eval/src/requires.rs` 328). I start no competing grammar: slice S1 ports the frozen one.

## 1. Rules for every slice

- **Verdict equality with today's reader:** each slice that reads a contract runs the same inputs through today's reader (flat contract, marker 5) and the new one, and compares **per-rule verdicts and violation identities**, not totals. A difference must be one of the 7 listed in `SCHEMA-AUTHORITY.md`, or the slice fails.
- **What stays flat until CT1 passes:** the four flat contracts remain the **only input of the merge gate** (`make self-check`): `native/architecture-contract.json` (75 components, 353 `requires`, 31 rules), `studio/…`, `docs/architecture/target/shell-contract.json`, `…/browser-contract.json`. **After** CT1, crate-level components may move to trees; the **49 internal parts and 147 of 353 grants** stay flat until the owner decides O1 or O2. No scan reads both for one verdict.
- **Cutover test CT1** (slice S7): same inputs (`native/`, the 5 product controls, the 27 fixtures) with the flat and with the tree input; equal verdict and equal violation identity per rule; equal owner for each of the 599 modules at crate level.
- One lead and one owner for each slice. At most one independent review for each. No slice widens the grammar.

## 2. Code slices (no authorization beyond the freeze)

| # | Slice | Owner crate | Files | Size (est.) | First positive test | First negative test | Verdict-equality check | Depends on |
|---|---|---|---|---|---|---|---|---|
| S1 | **Marker-6 reader**: validating newtypes that call the original predicates (`names.rs`, `policy/reference.rs`), `Seq`, the typed rules and declarations moved under it, the layout reader; schema generated from the types | `contract` | new `node6/*.rs` (+ `node_schema` successor) | 700–1,000 | all 31 valid example files read; generated schema bytes equal the frozen `contract.schema.json` | the 47 structural violations refused, each for the stated field | the 96-case parity corpus against today's reader: 88 equal, the 7 listed differences, 0 other | none |
| S2 | **Tree assembly and semantic checks SM1 to SM13, SM15 to SM17** (the reference model in Rust) | `contract` | `policy/directory_tree.rs` neighbor, new `semantic.rs` | 600–900 | the valid trees give 0 errors and the coverage notes | the 34 semantic violations, each under its SM code | differential: Rust result equals `semantic_check.py` on all examples; on marker-5 fixtures the old assembly result is unchanged | S1 |
| S3 | **`contract_v2` reads marker 6** and loads the tree in the scan path behind the same output | `core` | `contract_operation.rs`, `contract.rs` | 200–350 | the valid trees return `completed` (today: refused, `CORE-PROOF.json`) | a marker-5 node under the marker-6 reader is refused | flat input: Core output bytes equal on the 27 fixtures; flat scan unchanged | S2 |
| S4 | **Writer and identities**: marker-6 writer for Studio and MCP, document revision check, canonical authorization identity (content + paths + ownership) | `contract` (+ shell call sites) | `node_write.rs` successor | 400–600 | write then read gives the same node; layout move changes the document revision only | a stale document revision is refused; a moved node changes the authorization identity | `layout_digest.py` checks (10 of 10) reproduced in Rust | S2 |
| S5 | **MODEL reads the directory contract**: ownership from directories and manifests | `model` | `ownership.rs`, `tree.rs` | 400–700 | each of 599 modules gets the owner that the flat contract gives (crate level) | a module claimed by two components is `ambiguous` in Model and in Report | per-module owner equal to the flat result | S3; owner decision O1 or O2 |
| S6 | **EVAL reads the directory contract**: grants, `through`, `provides`, `types`, `uses`, module ports; replaces the module-port reading of `through` | `eval` | `requires.rs`, `published.rs`, `provider_door.rs`, `interface_lifecycle.rs` | 600–1,000 | the 5 product controls with tree input give the flat verdicts | a need without a grant, a member not in `uses`, a port under a restricted grant: refused by the stated rule | per-rule verdict and violation identity equal to the flat input | S5 |
| S7 | **SM14** (bindings and module ports against the collected facts) | `eval` (+ `model` accessors) | new `bindings.rs` | 400–600 | the 1,364 item entries and 34 module entries of the flat `public` lists are found by the collector (`public-forms.json`) | a binding equal to the derived one; a module path as an item binding; the HTTP route gives a coverage gap (UNKNOWN), never PASS | the flat `public` list equals the set derived from the tree on `native/` | S5 |
| S8 | **Signature and member comparison** (type comparison, GAP rule) | `model` + `eval` | new `shape_compare.rs` | 500–800 | the 52 exact examples match | the 5 negative controls of `sigcheck.md`: MISMATCH or GAP | `sigcheck.py` and the Rust result agree on all 79 items | S6 |
| S9 | **CT1 harness and cutover** | `core` tests, gate config | harness + `architecture-system.json` parts | 300–500 | CT1 passes on `native/` | a seeded divergence (one moved owner) fails CT1 | this slice **is** the check | S3, S5, S6 (S7 for bindings) |

Order: S1 → S2 → (S3, S4) → S5 → S6 → (S7, S8) → S9. S3 and S4 can run in parallel; S7 and S8 can run in parallel. **Marked:** S5 + S6 are the slices that make **Model and Eval read the directory contract**; **S7 is SM14**.

## 3. Slices that need owner authorization (not code)

| # | Slice | Needs | Blocks |
|---|---|---|---|
| O1 | **Repository settings**: required reviews, code owners, signatures, so that the Git review can carry authorization (`AUTHORIZATION.md` C1 to C7) | owner decision; `gh` write access | the use of a tree entry as authorized (not the code) |
| O2 | **Supersession of AD-1810, AD-2405, AD-2665** where they conflict (`AUTHORIZATION.md` section 7) | owner decision records | O1 and the window approval rule |
| O3 | **Frame protocol**: `archkeel-core-frame-2` carries today's contract revision; marker 6 adds the authorization identity and the document revision. A frame schema change | owner decision; schema `archkeel-core-frame-2` or a new version | S4 output in the frame; Studio display |
| O4 | **Ownership option O1 or O2** (internal parts: drop, keep flat, or move files) | owner decision | S5, S9 for the 49 internal parts |
| O5 | **System interface Studio → shell** in `architecture-system.json:76-84` (a contract file; it is not declared today) | owner decision (B8) | cross-part check; not S1 to S9 |

## 4. Production gaps (one list)

1. Core refuses marker 6 (until S3). 2. Model and Eval read no directory node (until S5, S6). 3. SM14 does not exist (S7). 4. SM1 to SM13, SM15 to SM17 exist only in the Python reference model (S2). 5. Declared members and signatures are not compared with observed use (S8); Eval reports UNKNOWN for each GAP, never PASS. 6. The cross-part check (Studio → Python) does not exist; the HTTP edge is not an import (O5). 7. The canonical authorization identity and the writer's document-revision check do not exist (S4). 8. C1 to C7 and the repository settings are not established; entries on the tree stay "proposed" (O1, O2). 9. The Rust written-site route (D06, D07) and the D52, R02 measurements were not run. 10. CT1 does not exist; the flat contracts stay the gate (S9).
