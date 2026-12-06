# REMAINING-DECISIONS: only the open owner decisions (revision 6)

REVIEW ONLY. Not for merge. Production grammar stays on hold. Each decision has my recommendation. Group A does not wait for B, C or D.
Resolved items (new marker, FACTS dependency, `UNSUPPORTED`, constants and module ports, bindings, `layer`, lifecycle, members, identities) are in `RECONCILIATION.md`, not repeated here.

## A. Grammar

Recommended for approval (the owner recommends these six):

| # | Decision | One line |
|---|---|---|
| A3 | Enumeration values carry typed fields | 4 sum types are matched by `report`; a field without type or with an unknown type is refused |
| A4 | `async` on an operation and a method | `returns` is the reply value; an error is the second element of `result` |
| A7 | `lifecycle: planned` on the declaration | replaces the `planned` list; one declaration, one state |
| A8 | The layout file | outside the authorization identity, **inside** the document revision |
| A9 | One reader for marker 6 | typed rules and declarations; no marker-5 reader; flat contracts stay as bounded input until CT1 |
| A10 | Authorization identity | canonical content + relative paths + directory ownership; a moved node or renamed folder changes it |

Qualifications resolved in this revision; **recommend approval**:

| # | Decision | Resolution |
|---|---|---|
| A1 | Field inventory | public methods reuse the operation model (no second model); a type-only grant is `through: []`; final inventory in CONTRACT-MINIMAL.md section 1 |
| A2 | The 7 parity differences | listed in SCHEMA-AUTHORITY.md section 3; 96 cases, 88 equal, 0 unexplained |
| A5 | Members | a grant authorizes no member unless `uses` lists it; signatures compared with qualified identities, a generic or unverified type is a GAP (UNKNOWN from Eval), never a pass |
| A6 | Module ports | a port never bypasses a restricted `through`; open only if the grant lists it in `modules` (SU04) |

## B. Component architecture

| # | Decision | Recommendation |
|---|---|---|
| B1 | Eval API: adopt `verify` (planned in the example) and remove `static_serving`, `evaluate_tree`; gate `evaluate` | adopt step by step; start with the part that changes no behavior |
| B2 | Interfaces of Eval: 2, 4 or 1 (the examples use 3 for the current API) | 2 (`verification`, `rules`) after B1 |
| B3 | Two Eval items without an authorized public name (`HygieneRows`, `FixedRuntimeLoadRule`) | add a root re-export |
| B4 | Report reads 18 Eval types field by field (27 types touched) | **keep declared** until Eval offers a projection; then shrink |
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
