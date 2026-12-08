# Independent review: Studio Writer and compiler batch

Reviewed remote heads: `cutover/studio-fix-1` at `60fb275afb63216592e46b47d97ad016d08a50b4`; `cutover/compiler-fix-1` at `b1482d3c4d8ea958a52121d8c305f93656005051`.

## Studio Writer

- `src/archkeel/cli/core_explorer_http.py:119-162` enforces local host, exact Origin for writes, and same-origin Fetch Metadata. It decodes only envelope shape and calls `run_edit`; grammar and contract validation remain in Rust Writer.
- `studio/src/api/studio-api-contract.ts:1-34` accepts the typed Writer answer and typed contract tree. `studio/src/model/contract-edit-model.ts:1-70` builds typed edit payloads; its text splitting is input shaping, not grammar validation. No TypeScript authorization logic appeared in reviewed paths. Studio labels `authorized: false` and states authorization remains protected Git review (`ContractEditor.tsx:59`).
- `useContractDraft.ts:36-53` carries the Writer-returned revision to each subsequent edit. A stale refusal stops the batch, preserves pending edits, and reloads current state. The Writer owns stale-write prevention.
- A refusal, pre-Writer HTTP error, or ambiguous post-write result is displayed as a refusal/failure, not as an applied edit (`studio/src/api/studio-api-contract.ts:25-34`, `studio/src/model/contract-edit-model.ts:83-99`). Only `outcome === applied` enters the applied list.
- The HTTP handler rejects absent or foreign Origin on POST (`core_explorer_http.py:122-130`).
- The requested real-core tests were present by name and commit description, but I did not execute them. I cannot mark their real-Writer behavior verified from inspection alone. No finding for implementation; targeted verification remains required.

## Compiler batch

- The branch diff changes collector grants, Dart grammar grants, and one Rust impl-oracle test. The changed oracle retains the written-path counterexample (`tests/test_collector_native_rust_impl_oracle.py:286-296`) and requires every failing source that writes a path into the removed module to be reachable (`:244-251`).
- The oracle's baseline is a valid compile (`:200-207`), and mutation removes the selected impl blocks before collecting failures (`:235-243`). It does not weaken the assertion by accepting an unheld written path.
- No complete control/targeted-violation/mutation matrix for each compiler soundness fix was established from the narrow changed-file review. I did not run the expensive full cargo oracle. Status: partial review; do not treat as a complete soundness-batch approval.
- Executable counterexample is encoded in `test_a_written_path_into_a_module_is_a_held_reference_and_a_comment_is_none` (`:286-296`): a real `crate::m::g()` path is distinguished from comment-only `m::` and unrelated `n::`.

## Verification

LOCAL VERIFIED: source and test inspection only; no tests run.
CI-ONLY: real-core HTTP/browser behavior and the complete compiler oracle matrix.
