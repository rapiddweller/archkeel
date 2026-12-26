# AD-4463 Answer a definition search while the code index builds

**Status.** Accepted. The owner approved this change and its contract rights, 2026-12-24. Extends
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
  decides this, also on a new connection and after an empty commit. `probe_identity` returns an
  `InputCheck` with this state (`StoreState`); `CodeIdentity` holds only the inputs.
- Otherwise the search reads the project scan store and starts one background build. Hits give
  `building`, the gap `code_index_building`, no snapshot, `total_returned_by_scan: null` and
  `truncated: null`. Test files and nested definitions can be missing. A cursor page keeps the
  state of its first page.
- A search without hits in the project scan store waits for the complete index. A "no hit"
  answer therefore always comes from the complete index.
- `answer="complete"`, `scope="calls"` and `scope="tests"` wait, and their state is `complete`.
  The code index can change a call resolution, so an early call answer could be stronger than
  the complete one. All other code tools wait. Use `answer="complete"` for a snapshot, a total or
  a full file outline. [AD-4479](ad-4479-answer-a-written-call-search-while-the-code-index-builds.md)
  amends the rule to allow written calls, target not checked.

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
  connection share one lock.
- A cold "no hit" search scans the project first and then the code index. `answer="complete"`
  scans once.
- The measured costs of these limits are in the pull request and in
  [#3041](https://github.com/rapiddweller/archkeel/issues/3041), not in this record.
- `session_info` checks the inputs when no build runs and a build or an index exists.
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

## Amendment 2026-12-24, Part B: one input check for each query

**Status.** Accepted. The owner approved this part, 2026-12-24. It fixes
[#3097](https://github.com/rapiddweller/archkeel/issues/3097).

### Reason

A query checked the project inputs up to two times, and a check could serve a second query for two
seconds. An edit in these two seconds was not seen: a search gave no hit and the state `complete`.
[AD-4404](ad-4404-overlap-snapshot-input-checks.md) already refuses a time-based cache.

### Decision

1. Each query of the code tools checks the project inputs once, at its start. It passes the result
   as one typed value (`InputCheck`) to each step that needs it, also to the background build that it
   starts. No step checks again, and no check serves a second query. The check at the start of the
   server serves no query.
2. The answer describes the inputs of this check. `freshness_checked_at` is the start of the check,
   also when the query then waits for a build. The answer makes no statement about a later edit.
3. The store is selected by the keys of the check only.
4. A build can read other inputs than the check, because of an edit during the build. Then the
   query refuses the result with "sources changed while publishing the code index". The core also
   checks the inputs again before it publishes a store. That check stays.
5. **Exceptions.** `change_impact` and `compare_graphs` check the inputs again at their end when a
   side is a working tree. They compare two sides, and an edit between the two reads would give a
   difference that no revision has. They keep this second check and refuse the comparison when the
   inputs changed. Another tree of a comparison (a staged revision or a peer) has its own check.
6. `session_info` makes its own check when it needs the current inputs.
7. The pages of one verification belong to the query of its first page. The first page states the
   freshness and the `kind`. A page that a `cursor` selects makes no check and states neither of
   them. This also holds for the parts of a large row. Studio shows the state of the first page.
   The cursor holds the scope of its snapshot (`cursor_scope`). After a rescan with other inputs or
   another commit the old cursor is refused. A Discovery has one page, so it refuses each cursor.

### Limits

- Two queries in short sequence now pay for two checks. Before, the second one paid for none. The
  same holds for the verdict queries of MCP and of Studio, because they used the same cache.
- An edit during a query is not visible in its answer. The next query sees it.
- A cursor page continues the stored answer of its first page and makes no check.
- The check of a code query runs before its store selection opens. So the `startup_check_seconds` of
  a code index build is `null` ([AD-4467](ad-4467-show-the-store-timings-of-each-scan-in-the-mcp-session.md)).

### Checks

`tests/test_mcp_one_input_check.py`: a definition that is written, moved or removed between two
queries; a warm query runs one `check-identity`, two queries run two; a cold query and its background
build share one check; an edit during a build, during `change_impact` and during `compare_graphs` is
refused.

## Amendment 2026-12-25, Part C: Studio reads the callers from this index

**Status.** Decided by the lead, 25 December 2026 (agent-owned entries).

### Reason

Studio read the callers of a function from its snapshot. The snapshot links written calls for
Python only, so Studio and MCP gave different callers for the same function.

### Decision

1. For a function or a method, Studio reads **Observed callers** from the code index, through the
   operations of `shell-code` that MCP uses. The old snapshot list stays for modules and components.
2. The route `/api/v1/callers` is read-only. It takes an element ID, a cursor and a retry flag. It
   refuses a path and a query text.
3. The first click starts the build and does not wait. The page asks again until the index is
   ready. Another click or tab uses the same build. A failed build stays failed until the user
   selects **Load again**. The end of Studio stops the build and its core process.
4. The index describes the files on disk, and the page describes its snapshot. The answer names
   both. When they differ, the page says so. A cursor names its index and is refused for another one.
5. The index must hold the ID with the qualified name and the kind that the page shows. Else the
   answer is the reason `not_indexed` and no list. A Java or Kotlin ID holds a path and an offset, so
   an edit in place can give it to another definition. A list without
   rows says that this does not prove that no caller exists.
6. Each call site shows only its own line of source. More lines show a neighbour function that is
   no caller.

### Rejected alternatives

- A second call resolver in the snapshot: two owners of the same fact.
- The first definition answer of this record as the source: it holds no callers.

### Limits

- A Java call links only by its written names ([AD-4465](ad-4465-publish-written-jvm-calls.md)). No
  resolver reads Kotlin and Dart calls. Studio shows each call without a target as a possible caller.
- The warnings can hold a gap that belongs to the callers of a caller.
- For a definition that is no longer on disk, Studio says that the file changed or was deleted and
  asks for a new scan. It no longer shows the callers of the snapshot.

### Checks

`tests/test_studio_callers.py`: Studio and MCP name the same callers for Python, Rust,
TypeScript and Java; a Java name or owner that changed in place;
an edit, a removed definition, two tabs, a refused cursor, a refused path; one build for repeated
requests; a failed build and its retry; the end of Studio stops the build.
