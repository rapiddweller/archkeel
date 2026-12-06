# REMAINING-DECISIONS: only the open owner decisions (revision 8)

REVIEW ONLY. Not for merge. Production grammar stays on hold. Each decision has my recommendation. Group A does not wait for B, C or D.
Resolved items (new marker, FACTS dependency, `UNSUPPORTED`, constants and module ports, bindings, `layer`, lifecycle, members, identities) are in `RECONCILIATION.md`, not repeated here.

## A. Grammar

**Approved by the owner:** A11 `omittable`, A13 error model, A14 refinement as `lifecycle: planned` reported as GAP, A15 no marker 7. **Accepted with named coverage gaps (A16):** CG1 tag key, CG2 untagged union, CG3 value constraints, CG4 name-to-reply dispatch (`ENFORCEMENT-MATRIX.md` section 8, `PROPOSAL-FOR-APPROVAL.md` section 6).

For approval (recommend approve all, then freeze):

| # | Decision | Recommendation |
|---|---|---|
| A12 (corrected) | `required_interfaces` stays removed because it **restated the grant**; the sentence "a need is observed use" is withdrawn. Allowed = grant, required = obligation, observed = fact | **approve** |
| A17 | `obligation: required` on a grant entry (absent: allowed only). Unmet = FAIL, UNKNOWN when evidence is missing, never PASS; allowed-but-unused is fine | **approve**; enforcement is a new clause (X9) that needs its own approval |
| A18 | `through` is **required**, no default: an absent `through` is refused; `[]` = type-only; ports open only if listed. Breaking, before any production use. Evidence: a provider gaining an operation widened the old default 8 → 9 silently and left the narrow grants unchanged | **approve** |
| A19 | The `refines` defect candidate (link a planned refinement to the declaration it refines) | **do not apply** now |

Earlier A1–A10 stay approved, except where A12 and A18 change them.

## B. Component architecture

| # | Decision | Recommendation |
|---|---|---|
| B1 | Eval API: adopt `verify` (planned in the example) and remove `static_serving`, `evaluate_tree`; gate `evaluate` | adopt step by step; start with the part that changes no behavior |
| B2 | Interfaces of Eval: 2, 4 or 1 (the examples use 3 for the current API) | 2 (`verification`, `rules`) after B1 |
| B3 | Two Eval items without an authorized public name (`HygieneRows`, `FixedRuntimeLoadRule`) | add a root re-export |
| B4 | Report reads 18 Eval types field by field (27 types touched) | **keep declared** until Eval offers a projection; then shrink |
| B16 | Each of the 353 flat grants needs an explicit operation list when translated (345 have none): who decides the list for each | the consumer's owner, from the reviewed observed use (a proposal, not an automatic copy) |
| B15 | Define `MapResponse` once as a checked-in schema for both ends (Data owner's proposal) and reference it | accept the hand-written schema as the single source; fix `total`, `coarse` and the optional keys in the sources |
| B5 | Cross-language edges: a node holds one language; Studio (TypeScript) calls the Python shell over HTTP | use the existing composition: parts with their own scan (`architecture-system.json:5-75`) and a system interface between parts (`:76-84`, Studio→shell is not declared today); no change to `scan` |
| B6 | HTTP route has no public code item to bind (`core_explorer_http.py:262`), so SM14 reports a coverage gap | accept the gap; do not invent a binding |
| B7 | Uses through a public module path (677 in 25 crate pairs) | allow published modules as `modules[]`; keep the crate root as default (AD-608) |
| B8 | Level-1 channels (Studio to shell, MCP to shell, core to report-explorer) | declare them in the system document |
| B9 | Policy after observation (D09); one Model owner query (D10, D11, R14) | add the Model query before the ownership cutover |
| B10 | `save_reply` and `ingest_reply` (D21) | gate as a test seam |
| B11 | Retained forms and assembly owner (D35 to D39) | FACTS assembles, Wire encodes |
| B12 | Typed query operations; the agent's SQL (D52, D54) | typed operations through `relations` |
| B13 | Intra-crate checks (49 internal parts, 147 of 353 grants) | keep in the flat contract until CT1; then decide O1 or O2 |
| B14 | Boundary order after Eval | `eval`→`model`, `report`→`model`, then `contract` |

## C. Implementation and migration

| # | Decision | Recommendation |
|---|---|---|
| C1 | Ownership of internal parts: O1 crate level only, O2 move files | O1 now; O2 only for parts that need it |
| C2 | Type comparison (declared members against observed use; Model reads both) | build it; it makes `uses` measurable |
| C3 | `unused_public` for types by reach | extend after C2 |
| C4 | Removal candidates of level 2 (14 + 14 + 7) | review each; delete none for a count |
| C5 | Loader, differential harness and cutover test CT1, SM1 to SM17 in Core, SM14 with collector facts | build in that order |
| C6 | The canonical form of the authorization identity (A10) | build before D |

## D. Production authorization

| # | Decision | Recommendation |
|---|---|---|
| D1 | Establish C1 to C7 and the repository settings; supersede AD-1810, AD-2405, AD-2665 where they conflict | decide after A; without D, tree entries stay "proposed" |
