# FINDINGS-RECONCILED: 20 historical findings reconciled with commit `a2deb2e0b`

REVIEW ONLY. Review artifact, not for merge. The lead merges this table into the existing register (PR #2458, comments 7441244993 and 7441249055, findings text 7417237816). This file is **not** a second register. I edited no comment.
Scope (my list): D05, D06, D07 (decision authority); D09, D15, D33 (core, eval, report duties); D10, D11, R14 (ownership and relation calculation); D21, D32 (public interfaces and consumers); D29, R02 (contract ownership); D35 to D39 (FACTS, wire, store); D52, D54 (shared query). Not mine: D57 to D64 (Studio), performance (lead).
Status vocabulary (the register's): **open**, **partial**, **measurement needed**, **closed**, **superseded**. Evidence word per line: **command**, **file:line** or **test**.
Rules applied (revision 2): (1) no finding is assumed open; (2) a finding is **closed** only when a control shows that the cause is gone: a test, a product run, or a compiler-made item list. A text search (`grep`) or an inventory of consumers alone does not close a finding; it lowers the status to **partial** or **open** (owner qualification 12, review comment 7453576593 section 9).

## 1. The real interfaces first (consumers, data, what stays private)

| Interface (provider to consumer) | Public surface used today | Data exchanged | Private (not an interface) |
|---|---|---|---|
| `eval` to `core` | 7 functions in production (INTERFACE-INVENTORY.md 1.2) | `RunRows`, `Evaluated`, `RunGap`, `Conformity`, `WindowKind`, `TrojanHorses`, `HygieneRows` | the 88 internal `public` names of `eval-rules`, `eval-decide`, `eval-violation` |
| `eval` to `report` | `shape`; 27 type names | `Outcome`, `Violation` family, `Decision`, `RunScope`, `Evaluated` | same |
| `model` to `eval` | 84 of 87 public symbols used by other crates; Eval alone takes 64 | `Model`, `ModelTree`, `Import`, `Reason`, `Hygiene`, `PublicItem` | Model's graph construction |
| `model` to `report` | `Model::owner`, `ModelTree::models`, `tree::ComponentRelationship` | owner ids, relationships | – |
| `wire` to collectors and `store` | 12 public symbols; 7 used in production | `Head`, `Tail`, `Reply`, sections | stream internals |
| `facts` to everyone | 229 public symbols, 195 used | typed records, `SavedReply`, `Facts` | skipped live-only fields |
| `store` to `core` | `ingest_reply` (harness-gated use), `ingest_typed`, `Ingested`, `standard_library*` | `Ingested`, `Reply` | `save_reply` has test callers only |
| shell query: `explorer_queries.query` to HTTP and MCP | 1 function; 14 operations | `operation: str`, `args: Row` (dict), result `Row` | SQL |

Counts: `system_inventory.py` and `cargo metadata` (SYSTEM-REVIEW.md section 1).

## 2. Controls (positive and negative)

Equal counts do not prove equal facts. The controls below compare **identities and verdicts**, not totals.

| Control | Command | Result |
|---|---|---|
| **Product, 5 scenarios** (tiny Python projects in a scratch folder, real CLI and core): a public import passes; a private import also forbidden by a second rule; a grant without `through`; only `complete_requires`; no grant | `python3 evidence/controls/controls.py <repo> <scratch>` (`archkeel validate --json`) | `evidence/controls/product-controls.json` (table in 3.1) |
| Rust unit tests that act as controls (named in the rows) | `cargo test --offline -p archkeel-<crate> --lib -- <names>` with `CARGO_TARGET_DIR` in a scratch folder | all named tests `ok`: `evidence/controls/controls-rust.log` |
| Whole suites of the 6 crates | `cargo test --offline -p archkeel-eval -p archkeel-model -p archkeel-report -p archkeel-store -p archkeel-wire -p archkeel-facts --lib --no-fail-fast` | 276 + 120 + 143 + 40 + 38 + 56 passed, 0 failed |
| Python shell tests | `uv run --locked pytest tests/test_explorer_agent.py tests/test_explorer_queries.py tests/test_explorer_story_sql.py tests/test_explorer_mcp_hostile.py -q` | 26 passed |
| Set equality of the two query adapters | script over `core_explorer_http.py` and `explorer_mcp.py` | 14 of 14 operation names equal, as **sets**; the story tools differ (3 MCP tools, 2 HTTP routes), so equal totals would mislead |

### 3.1 Product controls on `complete_requires` (REQ), `interface_boundary` (IFACE), `forbidden_dependency` (NOPRIV)

| Scenario | status | REQ | IFACE | NOPRIV | Reading |
|---|---|---|---|---|---|
| `pass-public-import` (negative control) | PASS, exit 0 | PASS | PASS | PASS | a clean project passes: the controls can pass |
| `fail-private-import-all-rules` | FAIL, exit 1 | FAIL | FAIL | FAIL | one private import is reported by **all three** rules (D07: no rule hides another) |
| `private-import-grant-without-through` | FAIL | FAIL | FAIL | n.a. | a grant without `through` does **not** admit the private module (D06) |
| `private-import-only-complete-requires` | FAIL | FAIL | n.a. | n.a. | `complete_requires` alone refuses it: no divergence from `interface_boundary` (D06) |
| `no-grant-public-import` | FAIL | FAIL | PASS | PASS | a missing grant fails REQ although the interface is respected: the rules differ where they should |

Limit: Python collector only. The Rust written-site route (compiler facts) was **not run** (needs the pinned nightly facts): see D06.

## 3. The table

Columns: finding; commit; status; **actual cause and responsible component**; related current finding; required correction; acceptance evidence. Groups mark findings with one cause; a group is one work item, not several.

### Group A: evaluation inputs and decisions cross component lines (cause: Model, Core and Report hold inputs or policy that Eval should own)

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D05** | `a2deb2e0b` | **closed** (grant authority; three controls, not a text search) | Cause removed: `direction_types.rs` is deleted (commit `32482f33d` "Put door permissions and construct receipts in Eval"). `Crossing.permission` is computed in **Eval** (`native/eval/src/crossing.rs:14-22`). Controls that the cause is gone: (1) the compiler's item list of `archkeel-model`, private items included, has 4,021 items and none is named permit, grant, allow or authori except the reason cause `AllowedPairGaps` (a message, not a decision); `Import` has 19 fields and none holds a permission (`evidence/controls/model-private-items.json`, made by `evidence/scripts/model_items.py` from `cargo rustdoc --document-private-items`); (2) Eval decides: the tests `direction_tests::a_clean_run_passes_the_forbidden_and_the_sibling_rule` and `…a_forbidden_import_fails_also_when_it_is_a_type_only_re_export` pass (`controls-rust.log`); (3) product runs where the permission decides the verdict: a missing grant fails REQ although the interface is respected (3.1 row 5); a grant without `through` does not admit a private module (3.1 row 3). Limit: no test forbids a new permission field in Model; that control is proposed (an ArchKeel rule on Model fields). Not a claim that no authority defect remains: see D15, D33. | D15, D33, D09 | none | the three controls above |
| **D09** | `a2deb2e0b` | **open** (necessity of the second graph: measurement needed, lead) | `core::engine::derive_model` calls Eval's `decide_reach` **before** Model's `Graph::derive_for` (`native/core/src/engine.rs:296-299`) so a policy decision shapes an observation. A second graph is derived when a tree has mounts and a reach was applied (`engine.rs:314-319`). Component: Core (mediator) with Model (input) and Eval. | D15; SYSTEM-REVIEW.md level 3 (`decide_reach` stays an Eval operation) | Model derives the observed graph without policy; Eval decides the reach from it; the declared overlay is applied after (needs a Model API: owner decision) | test: `eval/src/trojan_horse_reach_tests.rs` stay green; add a differential on a mount tree: verdicts equal with one graph and with two; count `Graph::derive_for` calls per run (1 or 2) |
| **D15** | `a2deb2e0b` | **open** | `Named` is **defined in Report** (`native/report/src/ruling.rs:43-60`: 7 fields) but is the evaluation input: Core imports it (`core/src/rules.rs:13`), writes it (`core/src/engine.rs:133-147`, `dual_run.rs:308,321`, `rules.rs:66,77`), and hands 5 of its fields to Eval (`rules.rs:80-86,116`) before Report renders it. Responsible component: Report (owner of a type that it does not use for rendering alone). | INTERFACE-INVENTORY.md section 2 and 3 (`VerifyRequest`) | Eval owns the input (`VerifyRequest`, proposed); Report keeps only what it renders (`notes`, `contract_kind`) | command: `grep -n "archkeel_report::Named" native/core/src/*.rs` shows no evaluation use after the change; test: `report/src/ruling_tests.rs` unchanged; blocked on REMAINING-DECISIONS item 1 |
| **D33** | `a2deb2e0b` | **partial** | Pair checks and interface lifecycle moved to Eval: commits `f0ed35768` "Move contract hygiene assessment into Eval" and `27c5d6a07` "Decide interface lifecycle use in Eval" deleted `core/src/hygiene_pairs.rs` and `hygiene_interface.rs`; `eval/src/hygiene_pairs.rs` holds them. Residual: Core's `rule_allowances` (`native/core/src/hygiene.rs:168-188`) turns Eval's unused-allowance rows into holds that go **back** into `decide_run`. Component: Core. | INTERFACE-INVENTORY.md section 2 (R4) | Eval produces the hold from its own rows; Core stops reading `RunRows` | command: `ls native/core/src \| grep hygiene` lists `hygiene.rs` only (192 lines, 3 functions); test: after the change `core/src/hygiene_tests.rs` still passes and `rule_allowances` is gone |

### Group B: soundness of rules over shared observations (cause: checks that must be independent of each other)

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D06** | `a2deb2e0b` | **partial** | A written site is permitted only through a **published** path: `permits_written` checks `published_path(...)` first (`native/eval/src/requires.rs:215-243`), so a grant does not admit an internal symbol. No divergence from `interface_boundary` found. The Rust end-to-end counterexample (compiler facts) is missing. Component: Eval. | D07 | run the private-symbol counterexample on the Rust path | test: `drop_rule_tests::a_gap_that_the_drop_rule_drops_can_hide_a_private_name`, `dropped_gap_tests::a_dropped_gap_that_can_hide_a_private_name_holds_requires_and_the_run`, `dropped_gaps::tests::a_dropped_gap_between_two_seen_modules_can_still_hide_a_private_import`, `scoped_requires_tests::incomplete_publication_and_undecided_permission_both_hold_requires` ok; product controls 3.1 rows 3 and 4: both rules FAIL; **measurement needed**: Rust written-site run with `rust_type_reach` |
| **D07** | `a2deb2e0b` | **partial** (lowered from closed: the Rust written-site route was not run, the same standard as D06) | `model/src/interface.rs` is now 32 lines of route evidence, no rule logic (commits `6aa6b9edc`, `32482f33d`). `eval/src/interface.rs:12-35` filters only `permission == Some(false)`; it does not drop imports that another rule forbids. Independent rule counterexample on the **Python** route passes: one private import is reported by REQ, IFACE and NOPRIV (product control `fail-private-import-all-rules`); the negative control `pass-public-import` passes all three. Missing: the same counterexample on the Rust route (compiler facts). Component: Eval. | D06 | run the private-import counterexample with the Rust written-site facts (needs the pinned nightly) | product control (Python route) as above; test: `direction_tests` as for D05; **measurement needed**: Rust route with `rust_type_reach` |

### Group C: ownership and relation calculation duplicated in Report (cause: Model has no single query "which model and owner holds this module, and with which coverage")

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D10** | `a2deb2e0b` | **open** | `module_rows` selects the deepest model itself (`.rev().find(|model| model.holds(id))`, `native/report/src/topology_projection.rs:163-171`), asks `Model::owner` (`:174`), and recomputes the state `ambiguous` with its own `claims(...)` (`:179`). Model offers `holds` (`model/src/model.rs:306`) and `owner` but **no query for the owning model of a module**. Responsible component: **Model** (missing query), consumer Report. | D11, R14; OWNERSHIP.md (directory ownership will change the calculation) | Model exposes one query: owner, owning model, coverage state (owned, ambiguous, unowned); Report projects it | test: `report::html::explorer_tests::the_sheet_of_a_module_reads_owners_from_the_global_assignments` ok, `model::tests::a_module_has_an_owner_only_when_exactly_one_component_claims_it` ok (positive controls, single model); **no test compares Report with Model on a nested mount tree**: add one (negative control: a module claimed by two components must be `ambiguous` in both) |
| **D11** | `a2deb2e0b` | **partial** | Relationship rows come from Model (`ComponentRelationship`, `topology_projection.rs`), but `edge_rows` also reads raw `facts.imports` targets and the raw `Section::Imports` records (`topology_projection.rs:200-262`, loop at `:253`) to build unresolved edges. Not proof of divergence. Component: Model (relationship semantics) and Report. | D10, R14 | Model owns the unresolved relationship; Report projects | test: `topology_projection::tests::component_edges_project_model_relationships_and_original_links`, `…one_pair_in_each_resolution_state_has_its_own_stable_identity`, `…origin_facts_keep_all_evidence_and_count_each_site_once`, `topology_declared::tests::declared_rows_use_the_model_counts_without_rolling_them_up_again` ok (they compare ids and evidence, not only counts); **measurement needed**: a case with an unresolved import that only the raw record holds, compared by endpoint identity |
| **R14** | `a2deb2e0b` | **measurement needed** (authority side = D10; cost = lead) | Repeated owner lookups: `owner_of` scans the components per module (`native/model/src/ownership.rs:54-64`); Report and Eval also look up owners. Eval's check that a model matches a rule is a real invariant (register text), not duplicate knowledge. | D10, D11 | one authoritative query first; index only after a measurement | evidence: a benchmark on nested components before any index (lead); the controls of D10 and D11 must stay equal |

### Group D: public interfaces without a consumer inventory (cause: the declared interface and the public symbols differ)

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D21** | `a2deb2e0b` | **open** (lowered from partial: an inventory of the callers does not change the cause) | `save_reply` is public (`native/store/src/lib.rs:93`) and is **not** in the 8 declared names of `COMP-NATIVE-STORE`. The inventory shows that its callers are **tests only**: `collect/src/rust_tests.rs:96,160,221`, `rust_witness_tests.rs:314`, `rust_signature_tests.rs:75`, `core/src/scan_trust_tests.rs:61,235`. The declared `ingest_reply` is used in production code only at `core/src/engine.rs:257`, inside `#[cfg(any(test, feature = "harness"))]` (`:255`). The cause (a public name that the contract does not state) is still there. Component: Store. | D32; SYSTEM-REVIEW.md 3.1 (14 test-only exports) | owner decision: gate both as a test seam, or declare `save_reply` | control after the change: `cargo rustdoc -p archkeel-store` lists no `save_reply` public symbol, or the contract authorizes it; the 7 call sites still compile |
| **D32** | `a2deb2e0b` | **closed** | Core's own interface-usage hygiene is gone (`hygiene_interface.rs` deleted by `27c5d6a07`). Usage is measured in Model (`Hygiene`, `PublicItem`) and decided once in Eval (`native/eval/src/published.rs:26-52`). | D21, D33 | none | commit `27c5d6a07`; command: `ls native/core/src \| grep hygiene`; tests: whole `archkeel-eval` suite 276 ok |

### Group E: duplicate ownership of the contract in memory (cause: the flat and mount form)

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D29** | `a2deb2e0b` | **open** | `Usable` holds `root` (a clone), the `tree` and `inside` (rule ids and kinds copied from the mounts): `native/core/src/contract.rs:90-98,260-274` (`root: tree.root().clone()` at `:270`). Component: Core. | R02; ENFORCEMENT-MATRIX.md (directory tree is read only by `contract_v2`) | one validated tree; remove `inside` with the cutover (not a retrofit) | test: equal verdicts on nested fixtures; command: `grep -n "inside" native/core/src/contract.rs` finds none after the cutover |
| **R02** | `a2deb2e0b` | **measurement needed** (lowered from open; the cause is shared with D29, which stays open; do not count twice) | `Model::of` copies the components (`contract.components().to_vec()`, `native/model/src/model.rs:81`) and the contract (`contract.clone()`, `:102`). The flat contract is 232,034 bytes (`wc -c native/architecture-contract.json`). A clone is not itself a defect; divergence and cost are not shown. Component: Model. | D29 | borrow or share the one tree, if a measurement shows a cost or a divergence | measurement: the allocation of one run on the native contract (a profile), or a test that one mutated copy diverges from the other; same control as D29 after the cutover |

### Group F: FACTS, wire and store duties (cause: assembly, codec and admission split across three crates)

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D35** | `a2deb2e0b` | **open** | `wire::typed::assemble` builds the FACTS `Reply` and `Facts` (`native/wire/src/typed.rs:48-80`). After it each producer sets typed fields on `reply.facts`: `python/src/reply.rs:153-156`, `rust/src/reply.rs:100-108`, `typescript/src/records.rs:137-140`. Component: Wire (assembly), producers. | D39 | FACTS assembles, Wire encodes (a decision) | test: `wire::typed::tests::the_typed_reply_equals_the_decoded_stream_value_and_bytes` ok (the byte equality stays) |
| **D36** | `a2deb2e0b` | **partial** (the limit is stated in code) | The typed reply and the stream differ **on purpose**: the stream keeps a "frozen statement set" (`native/rust/src/reply.rs:84-88`), the linked reply states routes. Compatibility is documented by comments, not by one document. Component: producers. | D37 | one statement of archive compatibility and trust limits | test: `wire::typed::tests::a_typed_reply_needs_each_declared_section_in_order`, `wire::stream::tests::a_section_that_the_head_does_not_declare_next_is_an_error` ok |
| **D37** | `a2deb2e0b` | **partial** | `SavedFacts` now archives `written_sites` and `scope_premise` explicitly (`native/facts/src/envelope.rs:62-75`). Four fields stay `#[serde(skip)]` by design ("live authority only"): `profile_limits`, `excluded_sources`, `namespace_packages`, `owned_files` (`envelope.rs:118,130,133,136`). Component: FACTS. | D36 | write the archive semantics in one place and test that a saved reply never regains live authority | test: `facts::schema::tests::saved_reply_schema_comes_from_the_writer_type`, `collect::python::tests::incomplete_collection_keeps_ambiguous_sites_in_a_saved_reply`, `rust::collect::reach_tests::saved_reply_reads_the_written_site_extension` ok; **measurement needed**: a round trip that asserts the four live-only fields stay empty after `ingest_reply` |
| **D38** | `a2deb2e0b` | **partial** | `Head` holds typed values (`Provenance`, `Vec<Input>`, `Vec<FileFact>`, `Vec<Target>`, `Validation`); one generic value remains: `dirty: Value` (`native/wire/src/stream.rs:44`). Component: Wire. | D35 | type `dirty` | command: `grep -n "Value" native/wire/src/stream.rs` (imports and `dirty`) |
| **D39** | `a2deb2e0b` | **open** (lowered from partial: the test shows that admission is apart from the codec, not that two encoders are needed) | Encoders: 2 (`wire::stream::encode_stream`, `stream.rs:182`; `store::save_reply`, `lib.rs:93`). Decoder: 1 (`store::decode::reply`, `native/store/src/decode.rs:19`). Admission is separate (`store::validate`). The register asks whether the archive and the stream need two encoders; nothing here answers it. | D35, D21 | state the retained forms; keep one decoder; decide on the second encoder | control after the change: a test that decodes the output of each encoder with the one decoder and compares the typed value; `store::construct_consistency_tests::a_real_ingest_refuses_conflicting_construct_identity` ok shows only the admission split |

### Group G: shared query semantics (cause: adapters and story code reach the data without a typed query)

| ID | Commit | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|---|
| **D52** | `a2deb2e0b` | **measurement needed** (lowered from partial: set equality of 14 names is an inventory) | The two adapters offer the **same 14 query operations** (set equality verified). The query takes `operation: str` and `args: Row` and returns `Row` (`src/archkeel/explorer_queries.py:226-233`): string-driven and untyped. MCP adds `stories`, `story_read`, `story_save` (17 tools in `explorer_mcp.py`); HTTP has `/api/v1/stories` and `/api/v1/story-chat`. No run shows that both adapters treat one bad input the same way. Component: Shared Query (shell). | D54; level 1 channels (SYSTEM-REVIEW.md 2) | typed operation and argument types; one story surface | measurement: send the same bad input (unknown operation, wrong argument type, missing argument) to both adapters and compare the typed error; `tests/test_explorer_queries.py`, `test_explorer_mcp_hostile.py` pass (26 with D54) but do not compare the two adapters |
| **D54** | `a2deb2e0b` | **open** | Direct SQL outside the common query: `explorer_agent.py` 9 `execute` calls (lines 38, 47, 66, 86, 112, 119, 131, 134, 138) and `explorer_stories.py` 3 (106, 111, 121), against 15 in `explorer_queries.py`. Component: Agent and Story code (shell). | D52 | route the relationship context through `relations` or a new typed operation; Story keeps selection and composition | test: `tests/test_explorer_agent.py`, `tests/test_explorer_story_sql.py` pass (26 with D52); command: `grep -c "\.execute(" src/archkeel/explorer_agent.py src/archkeel/explorer_stories.py` is 0 after the change |

## 4. Summary

| Status | Count | IDs |
|---|---|---|
| closed | 2 | D05, D32 |
| partial | 7 | D06, D07, D11, D33, D36, D37, D38 |
| open | 8 | D09, D10, D15, D21, D29, D35, D39, D54 |
| measurement needed | 3 | D52, R02, R14 |
| superseded | 0 | – |

2 + 7 + 8 + 3 = 20 findings, 7 cause groups (A to G). Groups A, C, E and G each have one cause: they hold 11 findings (4 + 3 + 2 + 2) and are 4 work items, not 11. The first revision of this file wrote 12 by mistake. Status changes against revision 1: D07 closed → partial; D21 partial → open; D39 partial → open; D52 partial → measurement needed; R02 open → measurement needed; D05 stays closed with a stronger control.

## 5. Owner decisions that these findings need

| # | Decision | Findings | Where |
|---|---|---|---|
| 1 | Approve `verify` and the Eval-owned `VerifyRequest` (moves `Named`'s evaluation half and `rule_allowances` into Eval) | D15, D33 | REMAINING-DECISIONS.md item 1 |
| 2 | Policy after observation: let Model derive the observed graph first and Eval apply the reach overlay | D09 | new: item 18 |
| 3 | A Model query for the owning model, owner and coverage state, before the directory ownership cutover | D10, D11, R14 | new: item 19 |
| 4 | Gate or declare `save_reply` and `ingest_reply` | D21 | new: item 20 |
| 5 | Retained forms and the owner of assembly (FACTS or Wire); type `Head.dirty` | D35 to D39 | new: item 21 |
| 6 | Typed query operations; where the agent's relationship context lives | D52, D54 | new: item 22 |

## 6. Limits

- Product controls use the Python collector. The Rust written-site route needs the pinned compiler facts and was not run (D06).
- Test names are taken from the existing suites. I added **no** test to the repository. Where a differential control is missing (D10, D11, D37) the row says so.
- Line numbers refer to `a2deb2e0b`. Not checked on `release/5.0`.
- "Closed" means: the cause named in the register is gone in the code and a control (a test, a product run or a compiler-made item list) passes. A text search or an inventory alone lowers the status. It does not mean that no other defect exists in that area.
- Changed-status commands are in the rows. I ran only the D05 control in this revision (`model_items.py`); the other lowered rows name the measurement that would close them.
