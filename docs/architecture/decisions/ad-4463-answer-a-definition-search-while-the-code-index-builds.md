# AD-4463 Answer a definition search while the code index builds

**Status.** Proposal. Only the owner decides the status. Extends
[AD-4462](ad-4462-reuse-code-evidence-within-one-snapshot.md).
The [evidence budget](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

The first `code_search` waits for the project scan store and for the code index. The project
scan store already holds the declarations of the production files. The code index adds test
files, nested definitions, calls and name resolution. It takes most of the time.

## Decision

### Input and output

- The input is one typed choice, `answer`: `first` (default) or `complete`.
- Each `code_search` answer has `index_state`: `building` for a first answer, else `complete`.
- `session_info.code_index` gives the state for the current inputs: `building`, `complete`,
  `failed` with `error`, or `null` (no index for these inputs).

### The first answer

- With `answer="first"`, a definition search checks the inputs before it opens a store selection.
  A fresh code store answers from the code index (`complete`). The core check of the code store
  decides this, also on a new connection and after an empty commit. `probe_identity` returns this
  state (`StoreState`) next to the identity; `CodeIdentity` holds only the inputs.
- Otherwise the search reads the project scan store and starts one background build. Hits give
  `building`, the gap `code_index_building`, no snapshot, `total_returned_by_scan: null` and
  `truncated: null`. Test files and nested definitions can be missing. A cursor page keeps the
  state of its first page.
- A search without hits in the project scan store waits for the complete index. A "no hit"
  answer therefore always comes from the complete index.
- `answer="complete"`, `scope="calls"` and `scope="tests"` wait, and their state is `complete`.
  The code index can change a call resolution, so an early call answer could be stronger than
  the complete one. All other code tools wait. Use `answer="complete"` for a snapshot, a total or
  a full file outline.

### One build record

- `code/first_answer.py` owns the background build of a connection. One record holds the inputs
  of the build, its result and its stop signal. `code_search` and `session_info` derive the state
  from this record, the published index and the current inputs. No failure is kept apart from the
  build, so a failure ends with its inputs.
- After a finished build for the current inputs, the next search waits. If the build failed, the
  waiting query builds again and reports its own error. So no early answer comes over a known
  failure, and no failing build repeats in the background.
- After an edit, the code store is stale, so a definition search with hits answers early again.
  It stops the build for the old inputs and waits until it ends. Then it scans the new inputs.
- A waiting query waits for the background build of the same inputs and reads its index; it
  starts no second scan. `change_impact`, `compare_graphs` and every other code tool that reads or
  builds an index first wait for the background build, or stop it when the inputs changed. So
  no two scans run at once.
- Closing the connection stops the build and its core process (`cancel_on_shutdown`).

### Store timings

- An answer from a fresh code index opens no store selection, so it does not replace
  `scan_timings.last`.
- `running` shows the latest of the running selections. A selection that ends does not hide
  another one that still runs.
- `code_index.state` is `building` from the start of the build until its store selection has
  closed. A client that reads `scan_timings` after a first answer waits while
  `session_info.code_index.state` is `building`. The bench does this; a server without
  `code_index` keeps the old wait.

## Limits

- A first answer waits for a running query of the same connection, because the queries of a
  connection share one lock. The review measured 3.19 s beside a waiting `calls` search.
- A cold "no hit" search scans twice and checks the inputs four times: the project scan store
  for the early read, then the code index. `answer="complete"` scans once and checks twice. On
  ArchKeel, two runs each: 5.09 s and 5.04 s against 4.77 s and 4.75 s.
- A new connection with a warm store checks the inputs once more than a waiting query: the early
  check, then the two checks of the waiting path. One check of ArchKeel took 0.21 to 0.31 s.
  The build keeps its own two checks in its store selection, so the bench measures it as a
  waiting query.
- `session_info` checks the inputs when no build runs and a build or an index exists. The check
  can reuse a result of the last two seconds.
- The single exploration store replaces the project scan store as the source. It keeps the answer
  format. Then the early read (`_FirstAnswer.answer`, `prepare_scan_store`,
  `DefinitionQuery.code_layer`) goes. `first_answer.py` and `index_state` stay only if the
  exploration store also builds in the background.

## Checks

`tests/test_mcp_provisional_search.py`:

- an early answer has no total and `truncated: null`, and a cursor page keeps its state;
- a name only in a test file is found, and an edit gives one code scan;
- a published index answers a new connection at once, and a search on a fresh index keeps
  `scan_timings.last`;
- a test search and a calls search wait and give `index_state`;
- a failed build makes the next search wait and build, and a failing waiting query reports its
  own error and starts no background build;
- `session_info` follows the current inputs after an edit, a failed build and an undone edit;
- `change_impact` waits for the background build, and an edit stops the build for the old inputs;
- the build state covers the start and the end of its store selection, and the wait ends after a
  failed and a stopped build;
- the early read holds the store lease, and closing stops the core process.

`tests/test_mcp_scan_timings.py`: a second store selection keeps the running one.
`tests/test_bench.py`: the bench waits for the build, keeps the index state of the first
definition, and stops when the answer does not name the definition.
