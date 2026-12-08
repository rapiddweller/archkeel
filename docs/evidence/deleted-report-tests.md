# Deleted report tests: guarantee ledger

Decision: the standalone HTML Report, its Report Explorer and its gallery are removed from 5.0
(owner decision, 2026-12-08). Studio is the one interactive view. This ledger names, for each deleted
test file or test, the guarantee it stated and what became of it.

- **RETIRED**: the guarantee was about the retired page, script or gallery. Decision: HTML Report removal.
- **COVERED**: a surviving test states it. The test is named.
- A guarantee that fits the surviving surface (Frame, verification query, Studio, CLI) is COVERED by
  a test written for it in the same change. Nothing is left unaccounted.

## Files deleted with `native/report/assets` (commit `00e4a36fb`)

| File | Guarantee it stated | Disposition |
|---|---|---|
| `test_report_a11y_focus.py` | A keyboard user sees a focus ring in both themes; the ring colour has at least 3:1 against its surface. | COVERED for the colour: `test_studio_token_contrast.py::test_status_words_and_labels_meet_aa_and_the_focus_ring_meets_three_to_one`. Ring placement on the page: RETIRED. |
| `test_report_a11y_names.py` | The first Tab stop skips to the result; a link before the Explorer skips its controls; chips and menu items have whole names. | RETIRED (structure of the page). Not claimed: keyboard and screen-reader acceptance of Studio (issue title below). |
| `test_report_box_chip_words.py` | A box describes deviations and derives no verdict. | COVERED: the client derives none: `tests/ts/verification_model.test.ts` (filters add nothing; a Discovery shows no verdict) and `test_explorer_verification_query.py` (the words are the core's). |
| `test_report_explorer_chip_bar.py` | The perspective bar wraps its chips and never scrolls them out of sight. | RETIRED (page layout). |
| `test_report_explorer_layout.py` | Grouping, edge routing, zoom and chip text of large Explorer layouts. | RETIRED (page layout). Studio layout is placed by the pinned ELK: `tests/ts/placement_api.test.ts`. |
| `test_report_explorer_matrix.py` | The page writer helper refuses a missing report and accepts a non-zero verdict. | RETIRED (helper of the page tests). |
| `test_report_explorer_presentation.py` | The key `p` cycles the perspective; the share menu copies a Mermaid diagram; the rule summary counts every frame status. | `p` and share: RETIRED. Counts: COVERED by `test_explorer_verification_query.py::test_a_fail_beside_an_unknown_shows_both_and_the_counts_are_the_core_words` and `test_explorer_verification_view_browser.py::test_the_view_shows_a_fail_beside_an_unknown_and_goes_historical`. |
| `test_report_explorer_state.py` | URL, history, deep link, selection and details state of the page Explorer. | RETIRED (page state). Studio state: `tests/ts/workspace_selection.test.ts`, `test_explorer_workspace_browser.py`. |
| `test_report_fact_sheets_rendered.py` | No filler word in any fact sheet of the page. | RETIRED (page text). Not claimed: wording of the Studio inspector. |
| `test_report_generated_assets.py` | The flow runtime equals its ordered parts; a stale artifact is refused; inline-script markers are refused. | Stale artifact: COVERED by `test_studio_assets_fresh.py` (stale generated modules). Inline script: COVERED by `test_studio_http_contract.py::test_the_page_admits_only_scripts_of_its_own_origin_and_holds_no_inline_script`. Assembly: RETIRED. |
| `test_report_graph_protocol_spellings.py` | The wire spellings of the graph protocol script stay byte-equal. | COVERED for the words that Studio reads: `test_studio_verdict_words.py`; relation kinds: `test_studio_relation_vocabulary.py`. Other page enums: RETIRED. |
| `test_report_label_contrast.py` | Label token pairs meet WCAG 2.1 AA in both themes. | COVERED: `test_studio_token_contrast.py` (the same token file, Studio pairs). Colour-vision simulation of language badges: RETIRED (badges). |
| `test_report_page_scripts.py` | Every script of a page has its hash in the policy; the Explorer starts; it starts without an animation frame. | Policy: COVERED by `test_the_page_admits_only_scripts_of_its_own_origin_and_holds_no_inline_script` and by every Studio browser test (the app starts under the policy). No animation frame: COVERED by `tests/ts/placement_api.test.ts::the layout arranges when the page never gives an animation frame`. |
| `test_report_sheet_rendered.py` | Gap records stay downloadable without the global list; the module sheet states the symbol limit once; an unknown owner is counted apart; chips stay inside the embedded Explorer; badge text stays in its badge. | Gap records: COVERED by `test_explorer_verification_query.py::test_every_gap_row_keeps_its_reason_and_the_count_is_the_one_of_the_core`. The rest: RETIRED (sheets and badges of the page). |

## Files deleted in the gallery removal (commit `354a19c7e`)

| File | Guarantee it stated | Disposition |
|---|---|---|
| `test_report_gallery.py`, `test_report_gallery_plants.py`, `test_report_product_page.py`, `test_report_capabilities.py` | The gallery shows each matrix run, invents no link and no verdict; plants show their violation block; the product page copies two runs; capability counts use the rows of the actual run. | RETIRED (gallery removal). "Invents no verdict": COVERED by `verification_model.test.ts` and `test_explorer_verification_query.py`. Plants still run: `test_cli_fixture_matrix.py`. |
| `test_cli_report_output.py` | A report file keeps the verdict of the accepted frame; unsafe paths, links and non-files refuse without a write; a failed write keeps the old file and leaves no temporary file; a missing folder refuses; forged HTML parts refuse. | Writing: COVERED by `test_cli_write_output.py` (all four cases) and `test_cli_timings_protocol.py::test_write_new_*`. Forged HTML parts, HTML options: RETIRED. |
| `test_cli_report_page.py` | The CLI page loads nothing, links to its gap file, reads the frame not a heading, shows a cycle once, links resolve, an UNKNOWN run shows no PASS on any box, cell or edge. | Page: RETIRED. UNKNOWN never PASS: COVERED by `test_explorer_verification_view_browser.py::test_an_unknown_run_never_shows_a_pass_and_names_what_is_missing`. |
| `test_cli_report_sidecar.py` | The companion file keeps every gap record and binds its bytes; it is not written for an unsafe target or for JSON output. | RETIRED (companion file). Gap records stay whole in the result: `test_every_gap_row_keeps_its_reason_and_the_count_is_the_one_of_the_core`; the JSON frame holds them all. |

## Single tests deleted

| Test | Guarantee it stated | Disposition |
|---|---|---|
| `test_cli_native_system_run.py::test_parallel_interface_graph_ids_are_unique` | Two interfaces between the same two components give two scene edges with distinct ids. | COVERED: `tests/ts/relation_bundles.test.ts` (parallel relations keep distinct ids in the Studio diagram). |
| `test_explorer_react_flow.py::test_offline_report_still_opens` | The offline report opens. | RETIRED. |
| `test_cli_explorer.py::test_explorer_serves_only_the_published_report` | `/report` is served only for the published report; the gap file route answers 409 after a change. | RETIRED. Replaced by `test_explore_asks_the_core_for_no_report_page_and_serves_none`. |
| `test_cli_explorer.py::test_observed_scan_preserves_names_across_cold_builds` | The observed scan of a copied project keeps names stable across cold builds. | RETIRED with the removed `_observed_scan` (commit `05554c859`). Not claimed. |
| `test_cli_status_authority.py`: gallery count and page status words | A gallery counts a CONDITIONAL_PASS apart; the page reads status words from the core. | RETIRED (page, gallery). Words: `test_shell_statuses_match_the_core_schema`, `test_studio_verdict_words.py`. |
| `test_cli_fixture_matrix.py`: page block | The report page shows the premises of a CONDITIONAL_PASS run in a browser. | COVERED: the premises loop on `frame["premises"]` in the same test; the Studio list of premises. |
| `test_system_parts.py`: gallery tests | Part ids valid and unique for gallery file names; one card for each part. | RETIRED (gallery). `release_system.py` checks the parts against the tree; `part_nodes` is tested. |

## Open issue titles (not created)

- "Studio: keyboard and screen-reader acceptance tests (skip to the diagram, whole names for chips and menu items)"
- "Studio: inspector wording check (no filler word in the fact text)"

## Topology and fixture-matrix tests (migrated, not deleted)

These tests read the `report --topology` frame, not the HTML page. They failed because they still wrote
the retired contract file (`architecture-contract.json`), read `COMP-*` ids, or read a scan response
as a bare frame. Each is migrated to a marker-6 tree. Guarantees kept, with the changes below.

| File / test | Guarantee | Disposition |
|---|---|---|
| `test_cli_report_topology.py` (budgets, forged section, old/forged topology refused, links the existing FAIL, unique module names) | The topology is a bounded read of the same run; a forged or absent section is refused; the budgets name the exact total. | COVERED, migrated: root node holds the rules; the frame is wrapped as a scan response (`wire`); mode `verification` is in the request. |
| `test_inside_components_keep_their_mount_parent` | An inside component keeps the mount parent of its node. | RETIRED: v6 has no mount parent. The node tree is covered by `test_cli_core_inside_trees.py`. |
| `test_a_planned_owner_...`, `test_an_external_import_...` | A planned owner owns no module; an import of a built-in is an edge. | COVERED, migrated. Changed fact: a built-in import is `builtin` and gives no component edge (`test_a_builtin_import_is_a_module_edge_and_no_component_edge`). The pseudo-component target `external` is RETIRED. |
| `test_cli_report_topology_declared.py` | Each requirement is a row with its import count, rationale and through-items; layers state the rule; a forged row is refused. | COVERED, migrated to nodes with `requires` grants and a `layer_order` rule. The through-item is the granted operation item. |
| `test_cli_report_topology_python.py` | A Python import of the platform or a library is typed. | COVERED, migrated. Platform imports are `builtin`, libraries are `external`; component edges hold only resolved imports (`test_the_component_edges_hold_only_the_resolved_imports`); the count of external imports on a component edge is RETIRED. |
| `test_cli_fixture_matrix.py` | Each fixture meets its product expectation. | Reads no HTML (no page block left). Three entries fail with UNKNOWN verdicts, not with a missing report: `F-architecture`, `F-architecture-tests`, `M-review-workflow`. They belong to the fixture owner; the expectation or the fixture changes, not this test. |


## `tests/test_cli_native_system_run.py` (old system document run)

The file tested the system document: parts with `config` and `interfaces`, one verdict built from
the verdicts of each part, and one HTML page for the system. The system document, the per-part
aggregation and the HTML page are retired. One run now reads the contract tree and Eval decides the
complete contract once (`system: true`, AD-3432).

| Test | Guarantee it stated | Disposition |
|---|---|---|
| `test_the_system_status_is_the_status_rule_over_its_parts` | The system status is the strongest finding among its parts. | COVERED, in one evaluation: Eval folds the rule rows in the order FAIL, UNKNOWN, CONDITIONAL PASS, PASS: `eval/src/run.rs` `tests` (`run_verdict`); a part that cannot give evidence holds the rules that read it: `core/src/scan_parts_tests.rs::a_component_without_a_part_configuration_holds_the_run_and_is_never_a_pass`, `…::a_proven_violation_beside_an_uncovered_component_is_fail_with_the_hold`. |
| `test_a_system_run_that_the_core_cannot_decide_is_refused` | A system the core cannot decide is refused by name. | COVERED: `scan_parts_mixed_tests.rs::an_invalid_node_of_a_later_part_refuses_the_run_before_any_collection`, `…::a_part_configuration_naming_an_external_collector_refuses_the_run_by_its_part`, `…::a_rule_that_a_profile_cannot_decide_is_refused_by_its_rule_id`; `scan_parts_tests.rs::a_part_with_a_broken_configuration_refuses_the_system_by_its_id`. |
| `test_the_report_of_a_system_is_one_page_with_a_separate_part` | One HTML page with a box for each part. | RETIRED (HTML Report). |
| `test_the_report_of_two_parts_that_name_one_component_is_refused` | Two parts that name one component are refused. | COVERED: `contract/src/policy/directory_tree_tests.rs::duplicate_id_reports_both_file_paths`; the model refuses two parts that hold one module (`JoinRefusal::DuplicateModule`): `model/src/graph/join_tests.rs`. |
| `test_an_interface_names_two_parts_and_a_schema_file_that_exists` | A system interface names two parts and an existing schema file. | RETIRED with the system document `interfaces`. In v6 a crossing between two parts is a declared `requires` with operations; the cross-language edge is declared and not measured: `scan_parts_mixed_tests.rs::a_declared_dependency_across_the_profiles_is_neither_a_violation_nor_a_measured_edge`. |
| `test_a_part_that_the_core_cannot_run_leaves_the_system_unknown` | A part that cannot run leaves the system UNKNOWN. | COVERED, stricter: the whole run is refused by the part id (`a_part_with_a_broken_configuration_refuses_the_system_by_its_id`); a component without a part holds the rules that read it. |
| `test_system_report_keeps_each_parts_order_and_unchecked_interfaces` | The page keeps the order of the parts and lists unchecked interfaces. | RETIRED (HTML Report; system `interfaces`). Each coverage row names its part: `scan_parts_tests.rs::a_valid_system_passes_and_every_part_is_named_in_the_frame`. |
| `test_system_report_browser_distinguishes_parts_from_components` | The page shows a part and a component differently. | RETIRED (HTML Report). |


## Topology and fixture-matrix tests (migrated, not deleted)

These tests read the `report --topology` frame, not the HTML page. They failed because they still wrote
the retired contract file (`architecture-contract.json`), read `COMP-*` ids, or read a scan response
as a bare frame. Each is migrated to a marker-6 tree. Guarantees kept, with the changes below.

| File / test | Guarantee | Disposition |
|---|---|---|
| `test_cli_report_topology.py` (budgets, forged section, old/forged topology refused, links the existing FAIL, unique module names) | The topology is a bounded read of the same run; a forged or absent section is refused; the budgets name the exact total. | COVERED, migrated: root node holds the rules; the frame is wrapped as a scan response (`wire`); mode `verification` is in the request. |
| `test_inside_components_keep_their_mount_parent` | An inside component keeps the mount parent of its node. | RETIRED: v6 has no mount parent. The node tree is covered by `test_cli_core_inside_trees.py`. |
| `test_a_planned_owner_...`, `test_an_external_import_...` | A planned owner owns no module; an import of a built-in is an edge. | COVERED, migrated. Changed fact: a built-in import is `builtin` and gives no component edge (`test_a_builtin_import_is_a_module_edge_and_no_component_edge`). The pseudo-component target `external` is RETIRED. |
| `test_cli_report_topology_declared.py` | Each requirement is a row with its import count, rationale and through-items; layers state the rule; a forged row is refused. | COVERED, migrated to nodes with `requires` grants and a `layer_order` rule. The through-item is the granted operation item. |
| `test_cli_report_topology_python.py` | A Python import of the platform or a library is typed. | COVERED, migrated. Platform imports are `builtin`, libraries are `external`; component edges hold only resolved imports (`test_the_component_edges_hold_only_the_resolved_imports`); the count of external imports on a component edge is RETIRED. |
| `test_cli_fixture_matrix.py` | Each fixture meets its product expectation. | Reads no HTML (no page block left). Three entries fail with UNKNOWN verdicts, not with a missing report: `F-architecture`, `F-architecture-tests`, `M-review-workflow`. They belong to the fixture owner; the expectation or the fixture changes, not this test. |
