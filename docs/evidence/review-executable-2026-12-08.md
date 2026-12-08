# Executable review: Studio Writer and compiler counterexamples

Reviewed exact refs: Studio `cutover/studio-fix-1` at `60fb275afb63216592e46b47d97ad016d08a50b4`; compiler `cutover/compiler-fix-1` at `b1482d3c4d8ea958a52121d8c305f93656005051`.

## Studio Writer

1. **CONFIRMED — stale revision cannot overwrite.** Command: `uv run --locked pytest -q tests/test_explorer_contract_http.py::test_two_edits_from_one_revision_apply_once_and_the_loser_sees_the_current_revision tests/test_explorer_authoring_browser.py::test_a_stale_revision_shows_the_conflict_and_the_current_revision_and_keeps_the_draft`. Observed: both tests passed. HTTP control produced one `applied`, one `refused` with cause `stale`; the tree contained only the winner. Browser displayed a conflict and kept the draft. Evidence: `tests/test_explorer_contract_http.py:87-107`; `tests/test_explorer_authoring_browser.py:115-138`.
2. **CONFIRMED — invalid schema edit is refused without file changes.** Included in command: `uv run --locked pytest -q tests/test_explorer_contract_http.py::test_a_refused_edit_names_its_cause_and_writes_nothing tests/test_explorer_authoring_browser.py::test_an_invalid_edit_shows_the_reason_and_writes_nothing`. Observed: both passed. The core returned `refused/invalid` with a message; file snapshots and browser `git diff` stayed empty. The ghost operation `verdicts.ghost` was refused. Evidence: `tests/test_explorer_contract_http.py:110-129`; `tests/test_explorer_authoring_browser.py:141-158`.
3. **CONFIRMED — missing same-origin Origin is refused.** Command: inline Python using `_ExplorerServer` and the real built `native/target/shell/debug/archkeel-core`; POST `/api/v1/contract/edit` with Host and JSON content type but no Origin. Observed: HTTP `403`, body `{"error": "Open Studio from its local page to edit."}`, and `files: []`. Evidence: `src/archkeel/cli/core_explorer_http.py:122-140`.
4. **CONFIRMED — missing provided operation does not persist as authorized.** The ghost operation control above used the real core and Writer. Observed: `refused/invalid`, non-empty reason, unchanged files. The Writer answer also sets `authorized` false by contract. Evidence: `tests/test_explorer_contract_http.py:116-129`; `studio/src/api/studio-api-contract.ts:25-34`.
5. **NOT RUN — failed Writer write is not shown as persisted.** I tried to induce a write failure by removing write permission from the fixture directory. The real Writer still wrote the edit, so this did not create a failed-write case. The temporary test failed because it observed a successful applied edit. It did not alter product files. I will not count this as confirmation. The UI code only records applied outcomes and reports caught errors (`studio/src/application/useContractDraft.ts:38-52`), but code inspection is not the requested execution.

Commands run for the four passing Studio cases:

```text
uv run --locked pytest -q tests/test_explorer_contract_http.py tests/test_explorer_authoring_browser.py
9 skipped: Studio Node.js 22 toolchain was absent at first run.
make studio-ui-install
make studio-ui-generate
uv run --locked pytest -q <five named HTTP/browser tests>
5 passed in 136.56s
```

The missing-Origin probe then returned the result listed above. The five tests used the real core and Writer. Studio assets were built with installed Node 26.3.1 because Node 22 was not installed; the build and tests passed.

## Compiler counterexamples

Command:

```text
uv run --locked pytest -q \
  'tests/test_cli_exact_runtime_window_approval.py::test_rust_approval_binds_the_expression_and_its_witness[unrelated-input]' \
  tests/test_cli_native_rust_selected_eq_edge.py::test_a_symbol_port_at_a_parent_module_fails_without_a_binding \
  tests/test_cli_native_rust_written_path_last_segment.py::test_a_unit_struct_operand_written_through_its_facade_is_decided_by_the_port
```

Observed: `8 passed in 165.83s`. These tests use the real release core and fixture repositories.

1. **CONFIRMED — rejected approval and missing evidence do not turn FAIL into PASS.** The unrelated-input mutation adds a public constant to the dependency while retaining the callback. Test assertions observe `FAIL` before and after the edit; with build disabled, missing evidence gives `UNKNOWN`. Evidence: `tests/test_cli_exact_runtime_window_approval.py:376-394`.
2. **CONFIRMED — parent-module symbol port does not hide the crossing.** The counterexample grants `native.app:Y`, where the parent module does not bind `Y`. Observed `REQUIRES = FAIL`. Evidence: `tests/test_cli_native_rust_selected_eq_edge.py:236-243`.
3. **CONFIRMED — unrelated `through` grant does not hide the crossing.** The test varies a facade's `through` value between the exact symbol port and an unrelated operation. Observed `PASS` only for `native.app.b:Y`; the unrelated grant produces `FAIL`. It checks three spelling forms. Evidence: `tests/test_cli_native_rust_written_path_last_segment.py:101-134`.

LOCAL VERIFIED: five real-core Studio tests; missing-Origin HTTP probe; three targeted compiler test groups (eight cases).
CI-ONLY: none claimed here. The failed-write UI case remains unverified.
