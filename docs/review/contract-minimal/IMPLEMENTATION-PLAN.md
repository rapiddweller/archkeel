# IMPLEMENTATION-PLAN: bounded slices after the grammar freeze (revision 2)

REVIEW ONLY. Not for merge. **Nothing is implemented.** The owner's freeze recommendation (`aff4bb11b`) is a recommendation: production implementation, protocol changes, permission changes and the gate cutover each need **explicit owner authorization**. Sizes are my **estimates**. Measured: scratch reader 386 lines (`evidence/grammar-v6/src/main.rs`); today's `node.rs` 223, `node_parse.rs` 135, `node_schema.rs` 428, `node_write.rs` 452, `core/src/contract_operation.rs` 229, `model/src/ownership.rs` 63, `eval/src/requires.rs` 328. No competing grammar: S1 ports the frozen one.

## 1. Rules for every slice

- **Verdict equality with today's reader:** same inputs through today's reader (flat, marker 5) and the new one; compare **per-rule verdicts and violation lists** (id and evidence), not totals. A difference must be an approved item of section 5, or the slice fails.
- **One authority per input:** no scan reads the flat and the tree contract for one verdict (section 6).
- One lead, one owner for each slice, at most one independent review. No slice widens the grammar.

## 2. Milestone M0: the early vertical slice (first milestone)

**Path:** Contract → Ownership → Model → Eval → published result, on ArchKeel's own boundary **Core → Eval** (crate level; no internal part involved).

**Valid example (must PASS).** Tree: `native/core/.archkeel.json` (grant to `eval`, `through: ["verification.decide_system"]`) and `native/eval/.archkeel.json` (provides `verification.decide_system`), plus the root with `complete_requires` and `interface_boundary` (the real rule kinds, `NATIVE-REQUIRES-COMPLETE`, `NATIVE-INTERFACE-BOUNDARY`). Core's real call `archkeel_eval::decide_system` (`core/src/system.rs:58`) is a published door under a grant.
Result the clients show (CLI `archkeel validate --json` and the Studio rule page; I record the exact bytes at acceptance by running them, I do not state bytes now): run status PASS; both rules PASS; 0 violations; the rule rows name components `core` and `eval`; the contract revision is today's digest (no frame change).

**Deliberate violation (must FAIL).** In a **scratch fixture copy**, not in `native/`: `core` calls the public but unpublished `archkeel_eval::evaluate` (a test API; `INTERFACE-INVENTORY.md` 3.3: public, no consumer, not in `provides`).
- **Deciding rule:** `interface_boundary` (`NATIVE-INTERFACE-BOUNDARY`). `complete_requires` stays PASS (the grant exists).
- **Component:** source `core`, target `eval`.
- **Result shown:** rule FAIL; violation `PrivateImport` with `id`, `rule`, `symbol = evaluate`, `source_component = core`, `target_component = eval`, and `cited` (`source_module`, `target_module`, `import` fact, evidence id of the import site); the reason is that the symbol is in no provided interface of `eval`.
- **No PASS without evidence:** if the collector cannot see the call (a gap), the rule reads **UNKNOWN** with its `Reason` (cause "module-pair gaps that the contract does not allow", `model/src/causes.rs`), never PASS. A second fixture seeds that gap and must read UNKNOWN. A contract that Eval cannot read (a tree without the reader) must refuse or read UNKNOWN, never PASS.

**Slices needed (minimal subset), in dependency order:** S1 (whole reader) → S2a (tree assembly, SM1 to SM3) → S3 (Core loads the tree for this scan) → S5a (ownership at crate level: option O1) → S6a (Eval reads grants and `provides` for `interface_boundary` and `complete_requires` only) → S9a (mini harness: flat versus tree on the valid and the violating fixture, same verdict and same violation list for the two rules).
**Left out of M0:** S4 (writer, identities), S7 (SM14), S8 (signature and member comparison), the other 11 rule kinds, Report and Studio display changes, the 49 internal parts, the frame protocol (O3), repository settings (O1), superseding ADs (O2), the cross-part edge (O5). **Needs from the owner before M0 code:** approval of the freeze, of S1 to S3, and of option O4 = crate level (O1 in section 7; I recommend it).

## 3. Slices (full plan)

| # | Slice | Owner crate | Files | Size (est.) | First positive test | First negative test | Equality check | Depends on |
|---|---|---|---|---|---|---|---|---|
| S1 | Marker-6 reader: validating newtypes over the original predicates, typed rules and declarations, layout reader; schema generated | `contract` | new `node6/*.rs` | 700–1,000 | 31 valid example files read; generated schema bytes equal the frozen schema | 47 structural violations refused | 97-case parity: 88 equal, the 8 approved differences, 0 other | none |
| S2 | Tree assembly and SM1–SM3, SM6–SM13, SM15–SM17 (SM4, SM5 retired with the need list; M0: **S2a** = SM1–SM3) | `contract` | `policy/directory_tree.rs` neighbor, `semantic.rs` | 600–900 | valid trees: 0 errors | 34 semantic violations under their codes | Rust result equals `semantic_check.py`; marker-5 assembly unchanged | S1 |
| S3 | `contract_v2` reads marker 6; tree loaded in the scan path | `core` | `contract_operation.rs`, `contract.rs` | 200–350 | valid trees `completed` (today refused) | marker-5 node under the v6 reader refused | flat input: Core bytes equal on the 27 fixtures | S2 |
| S4 | Writer and identities (document revision check, canonical authorization identity) | `contract` | `node_write.rs` successor | 400–600 | write then read gives the same node | stale revision refused; moved node changes the identity | `layout_digest.py` 10 checks in Rust | S2 |
| S5 | **Model reads the directory contract** (M0: **S5a**, crate level) | `model` | `ownership.rs`, `tree.rs` | 400–700 | 599 modules get the flat owner | module claimed twice is `ambiguous` | per-module owner equal | S3, **O4** |
| S6 | **Eval reads the directory contract** (M0: **S6a**, two rules) | `eval` | `requires.rs`, `published.rs`, `provider_door.rs`, `interface_lifecycle.rs` | 600–1,000 | 5 product controls: flat verdicts | the acceptance cases of `MAP-PAGE.md` section 8: missing grant, member not in `uses`, port under a restricted grant, refused by the stated rule (the contract-only need checks were removed with the need list) | per-rule verdict and violation list equal | S5 |
| S7 | **SM14** bindings and module ports against collected facts | `eval` (+`model`) | `bindings.rs` | 400–600 | 1,364 item and 34 module entries of the flat `public` lists found | binding equal to derived; module path as item; HTTP route → coverage gap | `public` derived from the tree equals the flat list on `native/` | S5 |
| S8 | **Signature and member comparison with the GAP rule — a PREREQUISITE of S9** | `model` + `eval` | `shape_compare.rs` | 500–800 | the 52 exact examples match | the 5 negative controls: MISMATCH or GAP | `sigcheck.py` and Rust agree on all 79 items | S6 |
| S9 | CT1 harness and cutover | `core` tests, gate config | harness; gate parts | 300–500 | CT1 passes on `native/` | a seeded divergence fails CT1 | the slice is the check | S3, S5, S6, S7, **S8** |

Order: S1 → S2 → (S3, S4) → S5 → S6 → (S7, S8) → S9. **S8 is not optional.** **CT1 requires from S8:** (a) 0 MISMATCH on every declared operation, method, record and enumeration of the tree; (b) every GAP is on an approved list (today 10 on the examples: generics, `impl Iterator`, inferred or unverifiable types, the HTTP route) and is reported by Eval as **UNKNOWN**, never PASS; a new GAP needs approval; (c) the 5 negative controls give MISMATCH or GAP; (d) the flat run makes no signature claim, so a signature cannot explain a verdict difference. Without S8 a tree can claim a type that nothing checked, so the cutover would trade a checked flat contract for an unchecked one.

## 4. Equality tests for the 13 rule kinds (all kept verbatim, typed)

Test form for every kind: **same inputs** (same repository, same collected facts), **flat contract** and **tree contract** (translated for crate-level components by the S9 harness), run both, compare **verdict and violation list** (id, rule, evidence ids) per rule. Components of a fixture that do not map to a folder stay flat and are listed as not covered.

| Kind | Real contract input (flat) | Fixture input | Equality test reads |
|---|---|---|---|
| `complete_requires` | `native` (4 rules in the 4 contracts) | `F-architecture`, `G-dart`, `H-typescript`, `M-review-workflow` | grants and needs per component (S6) |
| `interface_boundary` | real contracts (3 rules) | `F-architecture`, `G-dart`, `M-review-workflow` | published doors from `provides`, `types`, `modules` instead of `public` |
| `no_component_cycles` | real contracts (5 rules) | `F-architecture`, `G-dart`, `H-typescript`, `M-review-workflow`, `Q-approved-window` | the grant graph |
| `layer_order` | real contracts (3 rules) | `F-architecture` | `layer` |
| `complete_assignment` | real contracts (4 rules) | `F-architecture`, `G-dart`, `H-typescript`, `M-review-workflow` | the owner of each module (S5) |
| `unused_public` | real contracts (2 rules) | none (no fixture has it) → **seed one** | derived `public` list (S7) |
| `forbidden_dependency` | real contracts (5 rules) | `F-architecture`, `G-dart`, `H-typescript`, … | selectors; component names |
| `external_dependency_scope` | real contracts (24 rules) | `F-architecture`, `G-dart`, `H-typescript` | external scopes |
| `complete_external_scope` | real contracts (2 rules) | `F-architecture`, `G-dart`, `H-typescript`, `Q-approved-window` | external scopes |
| `file_size` | real contracts (3 rules) | none → **seed one** | file sources; does not read components |
| `forbidden_construct` | none in the 4 real contracts | `F-architecture`, `python-newer-syntax-demo` | constructs |
| `root_layout` | none in the 4 real contracts | `F-architecture`, `G-dart`, `H-typescript`, `Q-approved-window` | roots |
| `sibling_isolation` | none in the 4 real contracts | `F-architecture`, `G-dart`, `H-typescript` | sibling members |

Counts are rules in the four real contracts and fixtures by kind (read from the files). Kinds with no input (`unused_public`, `file_size` in fixtures; three kinds in the real contracts) need a seeded or fixture case before CT1 can claim them.

## 5. Intentional differences: each approved on its own

**No difference enters the cutover without its own approval.** Default if not approved: the translator refuses the construct, and that component stays flat.

| ID | Difference | Reason | Evidence | Effect on CT1 |
|---|---|---|---|---|
| X1 | `through` is `interface.operation` (today: free text; flat reads it as a module port) | one meaning; resolvable | parity row `through = ['a']`; flat: `requires.rs:29,48`; 8 of 353 grants use it | the 8 flat grants are translated by hand; listed |
| X2 | `planned` list replaced by `lifecycle: planned` (3 parity rows) | one declaration, one state | parity rows; `component.rs:57-65` | 0 of 75 flat components write `planned` |
| X3 | `null` is not a value for `declarations` and `layer` (2 rows) | one way to say absent | parity rows | none (flat files carry no null) |
| X4 | `scan` in a child is refused (1 row) | one measuring area for each repository | parity row | none |
| X5 | Marker 6, `forbidden_responsibilities` optional, `public` replaced by explicit lists | breaking marker; no Eval reader of the duty text | `CORE-PROOF.json`; `FIELD-COMPARISON.md` | derived `public` must equal the flat list (S7) |
| X6 | **New rule:** a grant authorizes no member unless `uses` lists it | members were never authorized | `CONTRACT-MINIMAL.md` section 3; SV21–SV23 | **not an equality item**: run as a separate "new rule" report; its findings do not enter the equality comparison until approved |
| X7 | **New rule:** a module port under a restricted `through` stays closed | a port must not bypass `through` | SU04, SU05 | same as X6 |
| X9 | **New check:** an unmet `obligation: required` on a grant is a violation of intent (FAIL; UNKNOWN when evidence is missing; never PASS): a new clause of `complete_requires` | positive architectural obligation, separate from allowed access | `CONTRACT-MINIMAL.md` section 3b; no rule kind of the 13 checks it | **not an equality item**: run as a separate report until approved |
| X10 | `through` is required (no default meaning "all operations"); each translated flat grant gets an explicit list | a provider that gains an operation must not widen a grant | `evidence/reachability.json`; 345 of 353 flat grants have no list | the harness lists each translated grant's explicit operations; a human reviews the list |
| X8 | Authorization identity (content, paths, ownership) replaces today's raw-byte digest as the authorization binding | a reformat must not change authorization; a moved node must | `layout-digest.json` (10 of 10) | not in CT1; belongs to S4 and O3 |

## 6. Bounded input: the 49 internal parts and 147 grants

- **Mechanism:** the existing flat contract (`native/architecture-contract.json`, named by `scan.contract` in the part config) stays the input for **only** the components that have no folder: the 49 internal parts of the 58 and their 147 inside-crate grants. The tree covers crate-level components. The harness config lists the bounded components by id; a rule never takes a component from both sources.
- **Owner of the mechanism:** the owner of S9 (contract owner), recorded in the harness config; the flat file's entries are owned by their current contract owner and change only by decision.
- **Removal condition (no date):** the flat contract stops being an input when **all** hold: (1) CT1 passes; (2) S8 passes with 0 MISMATCH and only approved GAPs; (3) O4 is decided: the 49 parts are retired by an **explicit recorded owner decision** (O1: their checks are dropped knowingly) or moved to folders (O2: their nodes exist and CT1 is equal on them); (4) every X-item of section 5 is approved or its component stays flat.
- **Deletion:** one commit removes the `scan.contract` line from each part config, deletes the flat JSON files, and removes the flat reader path; the gate (`make self-check`) must pass with the flat files absent, and `git ls-files '*architecture-contract.json'` must list none. There are not two permanent authorities.

## 7. Owner decisions: order and dependencies

- **O4 (ownership option)** before the ownership slices S5 and S9. I recommend crate level (O1) for M0.
- **O2 (supersede AD-1810, AD-2405, AD-2665)** before **O1 (repository settings, C1 to C7)**, because the settings implement what the superseding decisions say.
- **O3 (frame protocol versions):** coordinate with Compiler PR #2479 and Data PR #2476 (Facts 13 to 15, archive 14 to 16, per the owner; the diffs show `ProtocolVersion` V14 → V15/V16). **Overlap** (file lists; semantic overlap NOT VERIFIED, I did not read the full diffs): `schema/archkeel-core-frame-2.schema.json` (both PRs); `native/architecture-contract.json` (both; and S9); `native/core/src` (#2479 `frame_parts.rs`; S3 touches `contract_operation.rs`, `contract.rs`); `native/eval/src` (#2479 `builtin.rs`; S6 touches `requires.rs` and others); `native/report/src` (#2479 `ruling.rs`, #2476 `explorer.rs`); `native/facts`, `collect`, `rust`, `store` (both PRs; no slice touches them). **One merge order:** #2476 (Data: fixes the Facts and archive versions) → #2479 (Compiler, rebased on those versions) → the contract's frame change (O3, with S4's two identities) last, as one version step. S1, S2 and M0 touch none of the overlapping files and may proceed in parallel; S9 edits the overlapping flat contract, so S9 waits for both PRs.
- **O5 (system interface Studio → shell)** is independent of the code slices; it gates only the cross-part check.

```mermaid
flowchart TD
  F[freeze approved] --> S1 --> S2 --> S3 --> S5 --> S6
  O4[O4 ownership option] --> S5
  S2 --> S4
  S5 --> S7[S7 SM14]
  S6 --> S8[S8 GAP rule, prerequisite]
  S3 & S5 & S6 & S7 & S8 --> S9[S9 CT1 and cutover]
  M0[M0 vertical slice: S1 S2a S3 S5a S6a S9a] -.-> S9
  P2476[#2476 Data] --> P2479[#2479 Compiler] --> O3[O3 frame versions]
  S4 --> O3
  O3 --> S9
  O2[O2 supersede ADs] --> O1[O1 settings, C1-C7]
  O1 -.->|tree entries become authorized| S9
  O5[O5 system interface] -.-> X[cross-part check]
```

## 8. Production gaps (one list; M0 = the vertical slice)

| # | Gap | Closed by | M0 closes it? |
|---|---|---|---|
| 1 | Core refuses marker 6 | S3 | **partly**: for the Core → Eval trees only |
| 2 | Model and Eval read no directory node | S5, S6 | **partly**: ownership at crate level; two rules |
| 3 | SM14 does not exist | S7 | no |
| 4 | SM1–SM3, SM6–SM13, SM15–SM17 only in the Python reference model | S2 | **partly**: SM1–SM3 |
| 5 | Members and signatures not compared with observed use; GAP → UNKNOWN | S8 | no |
| 6 | Cross-part check (Studio → Python) does not exist | O5 | no |
| 7 | Canonical authorization identity and writer revision check do not exist | S4 | no |
| 8 | C1–C7 and repository settings not established; tree entries stay "proposed" | O2 then O1 | no |
| 9 | Rust written-site route (D06, D07) and the D52, R02 measurements not run | separate | no |
| 10 | CT1 does not exist; the flat contracts stay the gate | S9 | **partly**: S9a covers two rules |
