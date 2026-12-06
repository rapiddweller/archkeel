# Studio verification on the combined tree

This branch is a pinned evidence store for PR #2470 (issue #2474, milestone item 2). It holds screenshots, a relations trace, the reconciled findings D57–D64 and this index.
It is not a PR and must not merge (AD-282). Use the commit-pinned links only. It replaces the earlier branch `evidence/studio-acceptance-a2deb2e0b`, which is historical.
These are facts, not an acceptance.

## Identity

| Item | Value |
|---|---|
| Source tree | `1ae09180f` = `release/5.0` `6e8881267` + Data PR #2476 `df07a77a5` + Studio PR #2470 `603a42321`. A local merge commit; both merges had no conflict. |
| Studio commit | `603a42321` |
| REAL snapshot | `6071f465…` of `docs/architecture/architecture-system.json` at `1ae09180f`. Coverage incomplete. |
| STUDIO-SELF snapshot | `2c0ae4b5…` of `studio/archkeel.toml` at `1ae09180f` |
| FIXTURE | `fixtures/archkeel-target`, Target, contract revision `cfa0013c`. No scan. |
| Core | `archkeel-core` sha256 `c451d748dd6b17d7dab7543645003db4f548eb6042ab8f4d36b8726b6a07d675`, engine id `archkeel-core 1b668a86c5f13762…`. Built from tree `6ed3083cb` (`publish/t3`). `archkeel-core --check-build-tree native` exits 0 in the combined worktree. `git diff --stat 6ed3083cb 1ae09180f -- native` is empty. Not rebuilt. |
| Browser | Chrome, headless, 1440 × 900, dark theme. A caption bar of 46 px under each image holds label, snapshot, source, Studio commit and Core. The 900 px above it are the page. |

Labels: **FIXTURE** is illustrative Target data, never real architecture. **REAL** is a measured snapshot. **STUDIO-SELF** is ArchKeel measuring the Studio source (also REAL data).

## Launch time of the real architecture

**1,683 s (28 min 3 s)** from the command to the JSON line, with `ARCHKEEL_ALLOW_BUILD=1`, `SLOT_CLASS=diagnostic` through `with-build-slot.sh`.
The expected 36 s did not occur: the compiler cache did not apply to the new worktree path. `cargo check` compiled the workspace crates, the last one `archkeel_core`. I did not find the cause of the miss. The cache key may contain the worktree path (unverified).
The slot wait is part of the 1,683 s. I did not measure it apart.

## Screenshots

### Explore, real architecture (REAL)

| Image | What it shows |
|---|---|
| [REAL-01-explore-system.png](screenshots/REAL-01-explore-system.png) | System view, default facet `Interfaces`: four parts, one drawn declared interface, "86,531 underlying relations not drawn by the publisher", "Outside scope · 50,610", "Incomplete scope". |
| [REAL-02-explore-system-imports.png](screenshots/REAL-02-explore-system-imports.png) | The same view, Imports facet. |
| [REAL-03-explore-system-structure.png](screenshots/REAL-03-explore-system-structure.png) | The same view, Structure facet. |
| [REAL-04-explore-rust-core-imports.png](screenshots/REAL-04-explore-rust-core-imports.png) | Scope `Rust core`, Imports facet: layers and relations. |
| [REAL-05-component-eval-inspector.png](screenshots/REAL-05-component-eval-inspector.png) | Component `eval` selected at system scope: its Inspector. |
| [REAL-05b-rust-core-eval-inspector.png](screenshots/REAL-05b-rust-core-eval-inspector.png) | `eval` selected in scope `Rust core`. |
| [REAL-08-findings-rules-panel.png](screenshots/REAL-08-findings-rules-panel.png) | Findings panel (`More → Rules`): "Historical: FAIL · fresh", then one line per rule. The image shows the first rows; the full list (page text) also holds `NATIVE-EXTERNAL-PROC-MACRO2: FAIL` and `NATIVE-EXTERNAL-RUFF-PYTHON-AST: FAIL`. The panel shows no violation sites. |

### The five `interfaces` states (Interfaces facet, REAL)

| Image | State |
|---|---|
| [REAL-IF-1-interfaces-system.png](screenshots/REAL-IF-1-interfaces-system.png) | System scope: 1 drawn (`Core frame protocol`), 85 outside the facet. |
| [REAL-IF-2-interfaces-rust-core.png](screenshots/REAL-IF-2-interfaces-rust-core.png) | `Rust core`: 0 relations in the facet, 1,439 outside; 1 not drawn by the publisher. |
| [REAL-IF-3-interfaces-python-shell.png](screenshots/REAL-IF-3-interfaces-python-shell.png) | `Python shell`: 0 drawn, 570 outside; 1 not drawn by the publisher. |
| [REAL-IF-4-interfaces-studio-ui.png](screenshots/REAL-IF-4-interfaces-studio-ui.png) | `Studio UI`: 0 drawn, 146 outside. |
| [REAL-IF-5-interfaces-report-explorer.png](screenshots/REAL-IF-5-interfaces-report-explorer.png) | `Report Explorer`: 0 drawn, 5 outside, 0 underlying relations not drawn. The part has no relation row in the snapshot. |

Reachable and shown. Not reachable: a Rust interface from the whiteboard (Explore has no ball-and-socket view; see Design below).

### Story, Rules, Evidence in React (REAL)

| Image | What it shows |
|---|---|
| [REAL-09a-story-library.png](screenshots/REAL-09a-story-library.png) | Story library (6 stories). |
| [REAL-09b-story-opened.png](screenshots/REAL-09b-story-opened.png) | Story "archkeel studio — From a cold scan to the browser map", step 1 of 19. |
| [REAL-09c-story-step-4.png](screenshots/REAL-09c-story-step-4.png) | Step 4: an `Unknown` evidence state next to `Recorded`. |
| [REAL-10-story-evidence-source.png](screenshots/REAL-10-story-evidence-source.png) | Evidence: the Source view of `src/archkeel/cli/core_only.py`, line 322 marked. |
| [REAL-08-findings-rules-panel.png](screenshots/REAL-08-findings-rules-panel.png) | Rules (above). |

The relation Evidence page of an edge was not captured.

### Design, Target fixture (FIXTURE)

| Image | What it shows |
|---|---|
| [FIXTURE-01-design-system.png](screenshots/FIXTURE-01-design-system.png) | System view. |
| [FIXTURE-02-design-components.png](screenshots/FIXTURE-02-design-components.png) | Components view. |
| [FIXTURE-03-interface-ball-and-socket.png](screenshots/FIXTURE-03-interface-ball-and-socket.png) | `Evaluation`: provider `eval` (ball), consumers `orchestration` and `publisher` (sockets). |
| [FIXTURE-04a-interface-inspector.png](screenshots/FIXTURE-04a-interface-inspector.png) | Interface Inspector (top). |
| [FIXTURE-04b-interface-inspector-scrolled.png](screenshots/FIXTURE-04b-interface-inspector-scrolled.png) | Interface Inspector (consumers and providers). |
| [FIXTURE-05-contract-json-tab.png](screenshots/FIXTURE-05-contract-json-tab.png) | Contract JSON tab of `eval`. |
| [FIXTURE-06-interface-model.png](screenshots/FIXTURE-06-interface-model.png), [-collect](screenshots/FIXTURE-06-interface-collect.png), [-store](screenshots/FIXTURE-06-interface-store.png), [-publisher](screenshots/FIXTURE-06-interface-publisher.png) | Derived interfaces ("Derived from public operation names. No signature is published."). |
| [FIXTURE-06-interface-orchestration.png](screenshots/FIXTURE-06-interface-orchestration.png) | A derived interface without consumers and "No interface is declared." |

The Design mode is disabled for a measured snapshot, and the Explore mode for a Target. Both are the same page with another artifact.

### Remaining Studio violations (visible)

| Image or file | What it shows |
|---|---|
| [STUDIO-SELF-02-rules-panel.png](screenshots/STUDIO-SELF-02-rules-panel.png) | Rules of the Studio source, measured by ArchKeel on `studio/archkeel.toml`: `WINDOWS-ACCEPTED` **FAIL**; `FIXED-RUNTIME-LOAD`, `STUDIO-ASSIGNMENT-COMPLETE`, `STUDIO-COMPLETE-REQUIRES`, `STUDIO-INTERFACE-BOUNDARY`, `STUDIO-LAYER-ORDER`, `STUDIO-NO-COMPONENT-CYCLES` **UNKNOWN**; `STUDIO-FILE-SIZE` PASS. |
| [STUDIO-SELF-01-explore-system.png](screenshots/STUDIO-SELF-01-explore-system.png) | The Studio source in the Studio. |
| [data/windows30.md](data/windows30.md) | The 30 unapproved windows with `file:line` and component. App.tsx 8 · RulesPanel.tsx 2 · EvidenceSites.tsx 2 · Relations.tsx 2 · inspector/index.tsx 2 · inspector/view-model.ts 1 · DesignCanvas.tsx 2 · use-story.ts 9 · whiteboard/layers.ts 2. No window is approved. No permission was widened. |
| [REAL-06a-inspector-before-load-surface.png](screenshots/REAL-06a-inspector-before-load-surface.png), [REAL-06b-inspector-after-load-surface.png](screenshots/REAL-06b-inspector-after-load-surface.png) | **Inspector layout shift**, measured: after `Load surface` the heading "Provided interfaces" moves from y = 718 to y = 798 (+80 px) and "Declared interfaces provided" from 1,796 to 1,877 (+81 px). |

Not shown in an image, with `file:line`:

- `studio/src/shell/InspectorPanel.tsx:18`: DOM access (`document.getElementById("studio-tab-…")?.focus()`).
- `studio/src/whiteboard/MapDiagram.tsx:168`: its own placement call (`window.ArchkeelReportPlacement.layout`). A second call site is `studio/src/uml/use-placement.ts:13`.
- 6 rules UNKNOWN and 1 FAIL as in the table above. The first line of the validate output: `archkeel validate --config studio/archkeel.toml` exits 1 (FAIL).

## Tests of this exact tree

Command: `ARCHKEEL_REQUIRE_PREBUILT=1 uv run --locked --extra mcp python -m pytest tests/test_explorer_*.py tests/test_design_inspector.py tests/test_studio_design_ts.py -q --tb=line -n 2`, tree `1ae09180f`, core as above.

**13 failed, 310 passed, 1 skipped in 168.12 s.** The skip: `test_explorer_compound_browser.py:94` (needs `ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT`).

| Failure | Status | Cause |
|---|---|---|
| `test_explorer_entry_points.py` × 5 (`test_python_scripts_and_a_main_module_each_cite_their_evidence`, `test_a_real_python_project_without_entry_evidence_is_not_given_a_guess`, `test_an_unreadable_pyproject_makes_the_list_unknown`, `test_rust_bin_targets_are_declared_and_default_files_are_observed`, `test_package_json_bin_and_main_are_declared`) | **known** (listed in the PR body). Also fails on `release/5.0` `6e8881267` (run: 5 failed). | `AttributeError: module 'archkeel.cli.core_explorer' has no attribute '_observed_scan'` (`tests/test_explorer_entry_points.py:40`) |
| `test_explorer_verdict.py` × 4 (`test_verdict_has_status_exit_code_and_counts_in_equal_bytes`, `test_findings_list_each_violation_as_proven_in_rule_order`, `test_unknowns_name_the_dynamic_import_with_its_place`, `test_rules_and_windows_use_the_core_frame`) | **known**. Also fails on the Data head `df07a77a5` (run: 4 failed). It passes on `6e8881267`. | e.g. `assert ('FAIL', 1, 11) == ('FAIL', 1, 2)` (`:106`) |
| `test_explorer_compound_browser.py::test_compound_diagram_follows_published_layers[layers0]` | **known**. It passes on the Data head `df07a77a5` (3 passed), so it needs the Studio code. | `assert ['unpublished'] == []` (`:73`). Not traced further. |
| `test_explorer_design_uml.py` × 3 (`test_design_layout_uses_published_records`, `test_design_labels_keep_clear_of_cards_and_other_labels`, `test_named_interface_draws_only_the_published_signature_and_types`) | **new, not in the PR body list** | The tests import `assets/design/uml-layout.js` and `uml-geometry.js` (`tests/test_explorer_design_uml.py:14,86,120`). The head `603a42321` moved the code to `studio/src/uml/`. The test paths are stale. |

The 10 known failures of the PR body are exactly the first three rows. The 3 failures of the last row are new at head `603a42321` (the PR body numbers are for `6ed3083cb`: 311 passed, 11 failed). The viewport test of the PR body (`test_explorer_viewport_browser`) passed in this run.
Run on `1ae09180f` as well: `tests/test_report_generated_assets.py` and `tests/test_explorer_client_boundaries.py`: 6 passed. `tools/browser_runtime.py --check` and `tools/studio_ui.py --check`: exit 0. `archkeel validate --config studio/archkeel.toml`: FAIL (30 windows).

## Other files

| File | Content |
|---|---|
| [RELATIONS-TRACE.md](RELATIONS-TRACE.md) | Why relations are missing in the system view: counts per cause (86,531 and 50,610 reconcile), levels in the view, commands. |
| [FINDINGS-RECONCILED.md](FINDINGS-RECONCILED.md) | D57–D64 reconciled, for the register. |
| [tools/trace_relations.py](tools/trace_relations.py), [data/](data/) | The script and its outputs for both snapshots. |

## How this was produced

1. `git worktree add --detach` of `6e8881267`, `git merge df07a77a5`, `git merge 603a42321`. Read-only symlinks for `studio/node_modules` and `tools/browser-runtime/node_modules` (from `studio-closure`) and `native/target` (from `publish/t3`). No `npm ci`. No Rust build by me. The scan itself ran `cargo check` through the Collector (permission `ARCHKEEL_ALLOW_BUILD=1`).
2. Bundle: `uv run --locked python tools/studio_ui.py`.
3. Three servers on own ports (18851 fixture, 18852 real, 18853 Studio source). Chrome over the DevTools protocol with the helpers of `tests/explorer_support.py`. Real mouse events. No response was changed.
4. All my servers were stopped by PID at the end.

Limits: the page state is a desktop Chrome at 1440 × 900 only. The Evidence page of an edge, the light theme and keyboard use were not captured in this run. The combined merge commit `1ae09180f` is local; rebuild it by merging the two heads onto `6e8881267`.
