# AD-4463 Answer a definition search while the code index builds

**Status.** Proposal. Only the owner decides the status. Extends
[AD-4462](ad-4462-reuse-code-evidence-within-one-snapshot.md).
The [evidence budget](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

The first `code_search` waits for the project scan store and for the code index. The project
scan store already holds the declarations of the production files. The code index adds test
files, nested definitions, calls and name resolution. It takes most of the time.

## Decision

- The output state `index_state` is `complete`, `building` or `failed`.
- The input is one typed choice, `answer`: `first` (default) or `complete`. Each definition
  answer has `index_state`.
- A definition search with `answer="first"` reads a fresh code index at once (`complete`). The Core
  check of the code store decides this, also on a new connection and after an empty commit.
- Otherwise the search reads the project scan store and starts the code index build on one
  background worker. If it finds hits, it answers with `building`, the gap
  `code_index_building`, no snapshot and `total_returned_by_scan: null`. Test files and nested
  definitions can be missing. A cursor page keeps the state of its first page.
- A search without hits in the project scan store waits for the complete index. A "no hit"
  answer therefore always comes from the complete index.
- `answer="complete"` waits. `scope="calls"` and `scope="tests"` always wait, also with
  `answer="first"`; their state is `complete`. All other code tools wait. The code index
  can change a call resolution, so an early call answer could be stronger than the complete one.
- After an edit the code store is stale, so a definition search with hits answers early again.
  A waiting query waits for the running build and reads its store; it starts no second scan.
- A build for old inputs is dropped. A queued one does not run. A running one ends before the
  next one starts.
- A failed build gives `failed` with `index_error` and the gap `code_index_failed`, in each early
  answer and in `session_info.code_index`. No new background build starts for the same inputs.
  A waiting query builds again and reports its own error. Changed inputs start a new build.
- Closing the connection stops the build and its core process (`cancel_on_shutdown`).

## Limits

The single exploration store replaces the project scan store as the source. It keeps the answer
format. Then the early read (`_CodeTools._early`, `_CodeAnalysis.early`, `prepare_scan_store`,
`DefinitionQuery.code_layer`) goes. `index_build.py` and `index_state` stay only if the
exploration store also builds in the background.

## Checks

`tests/test_mcp_provisional_search.py`: early answer without total, a cursor page, a name only in
a test file found by a first answer, an edit gives one code scan, a new connection reads a published
index at once, a test search waits, a failed build stays visible, a source change drops the
pending build, the early read holds the store lease, obsolete builds neither run nor overlap,
and closing stops the core process.
