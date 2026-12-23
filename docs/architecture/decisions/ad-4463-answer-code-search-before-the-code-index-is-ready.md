# AD-4463 Answer code_search before the code index is ready

**Status.** Proposal for owner review. Extends
[AD-4462](ad-4462-reuse-code-evidence-within-one-snapshot.md).
The [evidence budget](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

The first code query waits for the Base store and for the code index. Base holds the
declarations and many written calls of the production files. The code index adds test
files, more calls and name resolution. It takes most of the time.

## Decision

- `code_search` asks for the Base store first. It then starts the code index build in
  the background, one build for each connection.
- Until the build ends, the answer comes from Base. It has `index_state` "building",
  the gap `code_index_building` and no snapshot. It omits test files, TypeScript calls
  and some Python calls.
- `wait=true` waits for the code index. `scope="tests"` always waits.
- `call_paths`, `change_impact`, `code_source` and the other code tools wait. They do
  not use a provisional answer.
- One worker thread publishes the code index ahead of time. A waiting query waits for
  it and then reads the published store on its own path.
- A build for old inputs is dropped. A queued one does not run. A running one ends
  before the next one starts. A failed build reports its error once. The next query
  starts a new build.
- A provisional answer holds the Base lease until its read ends.
- The connection waits for a running build before it closes.
- `shell-code` can read the Base store with `open_snapshot`. The architect approved
  this right.

## Alternatives and limits

A write queue for the SQLite files saves only the write time. A second language tier
for Rust needs a new request field and does not shorten the Python wait. A provisional
answer can list fewer results than the complete answer. An agent must not read a
missing row as proof of absence. The two builds run one after the other, so the total
time does not fall.

## Checks

`test_mcp_provisional_search.py` holds the build and reads the provisional answer. It
checks that test rows are absent, that `wait` returns them, that a failed build reports
its error once and that a source change discards the pending build. It also checks the
Base lease, that obsolete builds neither run nor overlap, and that close waits.
