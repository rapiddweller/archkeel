# REMAINING-DECISIONS (revision 4)

REVIEW ONLY. Review artifact, not for merge. Contract implementation stays on hold. I changed no Rust (the scratch crate is outside the workspace), no Studio code, no schema in a production path and no repository setting.
Status words: implemented / verified / proposed / blocked.
The 22 open items of revision 3 are split in four groups, as the independent review asked (RECONCILIATION.md section 1, point 9). **Group A can be approved without B, C or D.**

## Resolved by the owner and applied

| Decision | Applied how |
|---|---|
| The contract does not depend on FACTS; `TypeShape` is observed data | declared type form; no observed id, evidence, gap, definition path, source text or derived data |
| Bindings name authorized public items, never internal module paths | `ItemBinding` needs a colon; derived where unique, explicit otherwise (CONTRACT-MINIMAL.md section 2) |
| Eval stays the only decision authority; no `UNSUPPORTED` class | AD-3247; an undeclared signature is a coverage gap; only Eval gives UNKNOWN |
| Directories are the boundaries; no second ownership mechanism | OWNERSHIP.md |
| Rust is the grammar authority; schema generated from it | SCHEMA-AUTHORITY.md |
| C1 to C7 are required trust conditions | AUTHORIZATION.md 5a; absent means UNKNOWN |
| Breaking change, new marker | `archkeel-contract-6` |
| Two identities | authorization identity (Git review) and document revision (writer): CONTRACT-MINIMAL.md section 6 |

## Group A: grammar approval (6 of 22, plus the review's G1 to G9)

The nine decisions G1 to G9 are in RECONCILIATION.md section 6 with my position and reason. Items of revision 3 that A resolves:

| # | Item | Status in revision 4 |
|---|---|---|
| 3 | Unsupported signature of `decide_system` | resolved: no generics in v1; the one instantiation is declared (`core/src/system.rs:58-67`). Open for later: generics, if a second instantiation appears |
| 4 | An `UNSUPPORTED` result kind | **withdrawn**: AD-3247 |
| 5 | Enforce schema constraints from the grammar | resolved: validating newtypes; parity table; 38 of 38 violations refused |
| 8 | Constants (46) and whole modules (34) | resolved: `constants[]`, `modules[]` are modeled |
| 12 | Marker and rule head | resolved: marker 6; the rule head stays as today (`id, kind, rationale, provenance, decided_by`); `forbidden_responsibilities` optional |
| 13 | `layer` | resolved: kept (`layer_order` reads it; SM12) |

What the owner still decides in A (each is small):

1. Approve the field inventory (CONTRACT-MINIMAL.md section 1) as the v6 grammar.
2. Approve the 7 deliberate differences to today's parser (SCHEMA-AUTHORITY.md section 3). One is open: `scan.namespace` blank is refused here and accepted today.
3. Approve the enumeration value that carries fields (4 sum types need it: INTERFACE-INVENTORY.md 7.4).
4. Approve the layout file as the only place of presentation.

## Group B: component architecture (11 of 22)

| # | Decision | Options | Status |
|---|---|---|---|
| 1 | **The Eval API.** `verify` merges `evaluate_verification` and `decide_run` and takes two duties of core; `report` takes the decided result; remove `static_serving`, `evaluate_tree`; gate `evaluate` (INTERFACE-INVENTORY.md 3). **Until adopted, the contract declares the current 9 operations.** | approve all; approve only the no-behavior-change part; reject | proposed, blocked |
| 2 | **Interfaces of Eval: 2, 4 or 1.** | 2 (`verification`, `rules`), 4, 1. The examples use 3 interfaces of the current API (`verification`, `premises`, `rules`) | proposed |
| 6 | **Two Eval items without an authorized public name:** `HygieneRows` and `FixedRuntimeLoadRule` | add a root re-export, or keep the explicit binding and visible | blocked |
| 14 | **Uses through a public module path:** 677 occurrences in 25 crate pairs. AD-608: the crate root is the one public path. | allow published modules (`modules[]`); or require the crate root | open |
| 15 | **Declare the level-1 channels** (Studio to shell, MCP to shell, core to report-explorer) | declare in `architecture-system.json`; or leave implicit | proposed, blocked |
| 16 | **Order of the next boundaries** after Eval | accept; or choose another | proposed |
| 18 | **Policy after observation (D09)** | Model first, Eval overlay; or keep and state | open |
| 19 | **One Model query for owning model, owner and coverage (D10, D11, R14)** | add before the ownership cutover; or keep and add a differential test | open |
| 20 | **`save_reply` and `ingest_reply` (D21)** | gate as a test seam; or declare | open |
| 21 | **Retained forms and assembly owner (D35 to D39)** | FACTS assembles, Wire encodes; or state the split | open |
| 22 | **Typed query operations (D52, D54)** | typed operations through `relations`; or a new operation | open |
| new | **Intra-crate checks** (49 internal parts, 147 grants): retire, keep in the flat file with the coexistence of RECONCILIATION.md section 5, or move to folders (O2) | keep flat until CT1 passes | proposed |
| new | **Report reads 18 Eval types field by field.** Keep (declared, unchanged coupling), or add an Eval projection so that Report stops naming them (INTERFACE-INVENTORY.md 7.4, point 3) | the declaration shrinks only after the code change | proposed |

## Group C: implementation and migration (4 of 22)

| # | Decision | Status |
|---|---|---|
| 7 | **Ownership of the internal parts** (49 of 66 used only inside; O1 crate level only, O2 move files). Depends on the intra-crate decision above. | blocked |
| 9 | **Compare a declared type with the observed `TypeShape`** (Model reads both crates; no new edge). Needed to check that the declared minimum fields equal the fields a consumer reads. | proposed |
| 11 | **Extend `unused_public` to types by reach** (35 Eval types: 29 named by consumers; 0 removable) | proposed |
| 17 | **Removal candidates of level 2** (14 redundant exports, 14 test-only exports, 7 grants without observed use). None is deleted for a count. | blocked |
| new | the exclusive loader (tree or flat for one verdict); the differential harness for CT1; SM1 to SM14 in Core; SM14 needs the collector facts; the canonical form of the authorization identity | proposed, not built |

## Group D: production authorization (1 of 22)

| # | Decision | Status |
|---|---|---|
| 10 | **Establish C1 to C7** and the repository settings. C2, C3, C5, C6, C7 do not hold today. I set none. Also supersede AD-1810, AD-2405, AD-2665 where they conflict (AUTHORIZATION.md section 7). The grammar does not depend on D. Without D, tree entries stay "proposed". | blocked |

Not asked, not done: no worktree deleted; no new work package; no change to branch protection; no change under `native/`, `studio/` or `src/`.
