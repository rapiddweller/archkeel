# RECONCILIATION: the independent review of PR #2473 against this PR (revision 5)

REVIEW ONLY. Review artifact, not for merge. Source: review comment 7453576593 (head `a716b1066`) and the owner qualifications of 2026-12-06.
Verdict words: **accepted**, **refuted** (with the command), **partial**. Evidence is a command, a file or a result in `examples/RESULTS.json`.

## 1. The nine points

| # | Verdict | Reason and evidence |
|---|---|---|
| 1 | **accepted** | At `a716b1066` the Rust reader accepted 7 of 24 structural violations (S08, S10, S11, S14, S16, S20, S23; the PR said so itself in `SCHEMA-AUTHORITY.md` 2c and decision 5). Cause: `#[serde(transparent)]` newtypes with no check. Fixed: validating newtypes. Command: `GRAMMAR_CHECK=<reader> python evidence/scripts/make_minimal_v6.py <dir>` gives **47 of 47** structural violations refused (revision 5). The schema also differed from today's parser; see point 2 of section 3. |
| 2 | **accepted** | 13 stale statements in `ENFORCEMENT-MATRIX.md`. All corrected (revision 4 of that file; the list is section 2 below). |
| 3 | **partial** | Not representable were 1 of 6 target Eval operations, 4 of 35 types and 2 of 7 Report functions. Accepted: the count. Not accepted: the treatment. Revision 5 declares the **current** 8 Eval operations (and one planned), so only `decide_system` (generic) needed care: its one instantiation is declared. No `UNSUPPORTED` class (AD-3247). An undeclared signature is a coverage gap; only Eval turns it into UNKNOWN. |
| 4 | **accepted** | Consumer-side semantics were missing. Now stated in words and in examples: CONTRACT-MINIMAL.md section 3 (a grant covers operations, types, constants and module ports; `through` narrows operations only). |
| 5 | **partial** | Accepted: 33 of 35 types as `opaque` hid the data that Eval and Report exchange. The example now declares the structure that a consumer reads (17 records, 7 enumerations; 11 types stay opaque because the consumer only passes them or calls accessors; one planned record). Not accepted as stated: the review counts 28 named by consumers; the count in code is 26 types named by `report` in production code, 1 named only in a doc comment, and 1 function (`shape`) = 28 names; `core` names 3 more types. INTERFACE-INVENTORY.md section 7 gives the table with code lines. Command: `python evidence/scripts/report_reads.py <out>`. |
| 6 | **accepted** | The proposal did not keep the internal checks. Migration rule in section 5 below (bounded input and cutover test). |
| 7 | **accepted** | Four owners, five changes. HYPOTHESIS stays a hypothesis: no code was changed. Listed in REMAINING-DECISIONS.md list C. |
| 8 | **accepted** | 9 places depend on the flat contract. ENFORCEMENT-MATRIX.md section 3 keeps the change list. |
| 9 | **accepted** | 22 open items: 6 grammar (3, 4, 5, 8, 12, 13), 11 component design (1, 2, 6, 14, 15, 16, 18, 19, 20, 21, 22), 4 implementation and migration (7, 9, 11, 17), 1 production authorization (10). REMAINING-DECISIONS.md uses this split. Grammar approval does not wait for the other groups. |

## 2. Corrections to `ENFORCEMENT-MATRIX.md` (review section 3)

| Statement of revision 3 | Correction |
|---|---|
| "S7 no `definition_id`" | the old battery id is gone; `definition_id` is a structural refusal (ST14). SM7 is the `errors` rule |
| "`returns_error_index` … in FACTS" | removed; a declared error is the second element of `result` |
| "no field: the error is argument 1 of a `Result`" and "schema rejects an `errors` key" | the grammar has `errors`, allowed only when `returns` is not a `result` (SM7) |
| "7 other Eval types are opaque", "0 records in the Eval example" | 7 enumerations, 17 records, 12 opaque |
| "schema (shape tags)" | FACTS wording removed |
| "S7: an unproven part is UNKNOWN" | the contract-only test never gives UNKNOWN; it emits a coverage note; Eval gives UNKNOWN |
| "tuples … unsupported" | the grammar has `tuple` |
| `binding.qualified_name` | `binding` is one string `module.path:Name` |
| "S2, S3", "S21-S23", "S4, T9" | old battery ids; replaced by SM ids or by the battery file name |
| "S1 to S11" | SM1 to SM17 |
| "accept a new result class" | removed: AD-3247 |
| section "2b" after section 5 | now section 6 |

## 3. The schema against today's parser

1. Authority: one Rust definition per constraint; the schema derives from it (SCHEMA-AUTHORITY.md section 1).
2. Parity: 97 cases against the prebuilt Core, 88 equal, 8 deliberate differences with a reason, 0 unexplained (SCHEMA-AUTHORITY.md section 3; `evidence/parity-table.md`).
3. Scan roots (`native/`, `a//b`, `./native`, `native/./x`), `my dir`, `café`, duplicates, the 55 upper-case rule ids, the 34 names without a colon and U+001C text: all equal to today's parser. The 7 differences are listed in SCHEMA-AUTHORITY.md.

## 4. The doubted findings of `FINDINGS-RECONCILED.md`

Rule applied (owner qualification 12): close a finding only with a control that shows the cause is gone.

| Finding | Review doubt | Verdict | New status | Command or reason |
|---|---|---|---|---|
| D05 | closed on a text search | **partial**: the text search alone did not suffice; three controls now | closed | `python evidence/scripts/model_items.py <rustdoc json> <out>`: 4,021 items of `archkeel-model` (private included), none named permit, grant, allow or authori except a reason cause; Eval tests; product runs |
| D07 | closed without the Rust route | **accepted** | partial | the Rust written-site counterexample was not run (same standard as D06) |
| D21 | partial on an inventory | **accepted** | open | an inventory of callers does not change the cause (a public name that the contract does not state) |
| D39 | partial on one test | **accepted** | open | the test shows admission apart from the codec, not that two encoders are needed |
| D52 | partial on set equality | **accepted** | measurement needed | 14 names equal is an inventory; run the same bad input through both adapters |
| R02 / D29 | one cause counted twice; a clone is not a defect | **accepted** | R02 measurement needed; D29 open | measure cost or divergence |
| count | four groups hold 12 findings | **accepted** | 11 | A 4, C 3, E 2, G 2 |

Summary: closed 2 (D05, D32), partial 7 (D06, D07, D11, D33, D36, D37, D38), open 8 (D09, D10, D15, D21, D29, D35, D39, D54), measurement needed 3 (D52, R02, R14) = 20.

## 5. Migration: the 49 internal parts and 147 of 353 grants

Facts: 58 internal parts, 49 of them used only inside their crate; the flat `requires` has 353 entries: 206 cross-crate, 147 inside a crate. A directory tree at crate level cannot hold them (a Rust crate is one folder).

| | |
|---|---|
| **Bounded input** | the flat contract (`native/architecture-contract.json`, 75 components, 353 `requires`, 31 rules) stays the **authoritative input** of the merge gate (`make self-check`, four flat contracts) for the 49 internal parts and the 147 inside-crate grants. Nothing is retired. The tree is **added** for crate-level components only. |
| **How both run** | the gate scans the flat contracts as today. A tree is scanned beside them, and only after the cutover test below passes does it replace a flat input. No scan reads both for one verdict. |
| **Cutover test CT1** | on the same inputs (`native/`, the 5 product controls, the 27 fixtures) run the flat input and the tree input. Compare, per rule: the verdict **and** the identity of each violation; and per module the owner (599 modules). Equal totals do not count. CT1 passes only if every rule verdict and every violation identity is equal and every module has the same owner at crate level. |
| **What CT1 does not cover** | the 49 internal parts. They need the owner's decision O1 (drop them, keep them in the flat file) or O2 (move files into folders). Until then they stay in the flat file. |
| Status | proposed; not built; no test run. The harness is part of list C. |

## 6. The nine grammar decisions G1 to G9

| # | Review recommendation | Decision in this proposal | Reason |
|---|---|---|---|
| G1 | bump the marker | **accepted**: `archkeel-contract-6`; "additive" corrected | Core refuses marker 6 today (`CORE-PROOF.json`) |
| G2 | one definition per constraint, parity table | **accepted** | SCHEMA-AUTHORITY.md |
| G3 | drop `binding` in v1 | **not accepted** (owner qualification 3): derive where unique, explicit otherwise, with a check that it names an item and not a module path | TypeScript and re-exports need it; the 2 module-path bindings are refused |
| G4 | grant semantics | **accepted** | CONTRACT-MINIMAL.md section 3 |
| G5 | constants and modules outside v1 | **not accepted** (owner qualification 4): `constants[]` and `modules[]` are modeled | 1,398 real entries fit (`evidence/public-forms.json`) |
| G6 | undeclared signature is UNKNOWN from Eval; half signature invalid; no generics | **accepted** | AD-3247; ST16 |
| G7 | reuse the 13-kind catalog; type or remove `declarations` | **accepted and widened** (owner qualification 7): the complete catalog with typed parameters and `declarations` verbatim (window approvals, premises, budgets) | judged by today's reader |
| G8 | layout outside the digest | **accepted**: outside the authorization identity, inside the document revision | CONTRACT-MINIMAL.md section 6 |
| G9 | cuts: `layer`, child `scan`, `forbidden_responsibilities`, interface `name`, lifecycle by absence | child `scan` and interface `name`: **accepted**. `layer`: **not accepted**: `layer_order` is in the catalog and reads it. `forbidden_responsibilities`: kept, now optional (no Eval reader; documentation). Lifecycle by absence: **not accepted**: no evidence for the derivation; `planned` stays as today | catalog reuse; YAGNI both ways |

## 7. Owner qualifications and where each is answered

| # | Where |
|---|---|
| 1 breaking marker | CONTRACT-MINIMAL.md header, G1 |
| 2 one definition per constraint, parity table | SCHEMA-AUTHORITY.md |
| 3 bindings | CONTRACT-MINIMAL.md section 2 |
| 4 constants, modules, module ports | CONTRACT-MINIMAL.md sections 1 and 3; INTERFACE-INVENTORY.md section 4; Studio example |
| 5 one grant per provider, access semantics | CONTRACT-MINIMAL.md section 3 |
| 6 no generic types, incomplete signature refused, no `UNSUPPORTED` | CONTRACT-MINIMAL.md section 4 |
| 7 verdict semantics, full catalog, window approvals | CONTRACT-MINIMAL.md section 1; SCHEMA-AUTHORITY.md |
| 8 two identities | CONTRACT-MINIMAL.md section 6; AUTHORIZATION.md section 4b |
| 9 internal boundaries during migration | section 5 above |
| 10 the 27 Eval types | INTERFACE-INVENTORY.md section 7 |
| 11 Studio example, guarantees, limits | PROPOSAL-FOR-APPROVAL.md |
| 12 challenged findings | section 4 above; FINDINGS-RECONCILED.md |

## 8. The owner's final corrections (revision 5)

| # | Correction | Where applied |
|---|---|---|
| 1 | Studio to the Python shell over HTTP, sides named | `examples/studio` (`studio-api` = `studio/src/studio-api.ts`; `shell-http` = `core_explorer_http.py`; `shared-query` = `explorer_queries.py`; `studio-shell` is the internal folder `studio/src/shell`); PROPOSAL-FOR-APPROVAL.md section 3 |
| 2 | `layer` kept; one lifecycle state, no second list | CONTRACT-MINIMAL.md section 1; SM17; `examples/minimal` (`verify` and `VerifyRequest` are `planned`); ST38 |
| 3 | Typed variant fields | ST37, SV20; `Violation` |
| 4 | Empty `scan.namespace` accepted | SCHEMA-AUTHORITY.md section 3 (consumer `collect/src/config.rs:346` is the collector, not the contract) |
| 5 | Type members explicit, default none | CONTRACT-MINIMAL.md section 3; SM15; SV21 to SV23, ST39 to ST44 |
| 6 | Module port cannot bypass `through` | SM16; SU04, SU05 |
| 7 | Authorization identity with paths and ownership | AUTHORIZATION.md section 4b; `evidence/layout-digest.json` (10 checks) |
| 8 | Examples against the real source | `evidence/sigcheck.md`; CONTRACT-MINIMAL.md section 8 (3 mismatches found and fixed) |
| 9 | Asynchronous semantics | `async`; CONTRACT-MINIMAL.md section 4 |
| 10 | No marker-5 reader in the production design | CONTRACT-MINIMAL.md section 7 |
| 11 | Eval-to-Report type list not shortened | 27 Report-facing types declared, 27 `uses` entries; INTERFACE-INVENTORY.md 7.5 |

## 9. Closing the grammar decisions (revision 6)

| # | Correction | Where applied |
|---|---|---|
| 1 | Methods reuse the operation model | grammar `methods[]` = `Operation`; `examples/minimal` (methods from the real signatures, `evidence/scripts/gen_methods.py`); SV27, SV28, ST45 |
| 2 | Type-only grant | `through: []`; valid in `native/report/.archkeel.json`; negative SV26 |
| 3 | Module port cannot bypass `through` | stated once in CONTRACT-MINIMAL.md section 3; SU04 kept |
| 4 | Several scan languages | CONTRACT-MINIMAL.md section 6b (`architecture-system.json:5-84`, `system.rs:58-90,397`); a node cannot mix languages |
| 5 | Layout outside the authorization identity, inside the document revision | AUTHORIZATION.md 4b, proposal, matrix, remaining decisions, field comparison (old wording removed) |
| 6 | Qualified identities; a generic or unverified type is a GAP | `evidence/scripts/sigcheck.py`, `rustsig.py`, `evidence/sigcheck.md`; matrix row; 5 negative controls |
| 7 | Production gaps explicit | ENFORCEMENT-MATRIX.md section 7; proposal section 4 |

## 10. Closing the grammar (revision 8)

| Owner decision | Where applied |
|---|---|
| A11, A13, A14, A15 approved | `omittable`; `errors` versus `result` (`Error` for the TypeScript rejection, `HttpError` for the route, `ValueError` for `query`); `MapView` planned and unreferenced (GAP, SM19); no marker 7 |
| A16 accepted with named coverage gaps | `ENFORCEMENT-MATRIX.md` section 8 and `PROPOSAL-FOR-APPROVAL.md` section 6 (CG1 to CG4) |
| A12 corrected | allowed, required and observed are separate; `obligation: required` (A17); "a need is observed use" withdrawn (`CONTRACT-MINIMAL.md` section 3b) |
| Narrow grants | `through` required, no default (A18); `evidence/reachability.json`; parity difference 8; migration of the flat grants (B16, X10) |
| Example corrections | `view` keeps `string`; `Error` instead of a bare `text`; the other examples checked against their `throw`, `raise` and `reject` sites (`MAP-PAGE.md` section 4) |
