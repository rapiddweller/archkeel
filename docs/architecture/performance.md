# Performance measurement: the method

This page states how ArchKeel measures the speed of the first code exploration through the MCP
server. It holds the method only. Every number, date and measured commit is in the pinned issue
[#3041](https://github.com/rapiddweller/archkeel/issues/3041)
([AD-282](decisions/ad-282-keep-plans-and-evidence-out-of-the-repository.md)).

## What a session measures

A session starts `archkeel-mcp --root <project>` (the default start) over stdio. It asks two
questions, then reads the stage times once from `session_info` `scan_timings` (issues #3039 and
#3043). The times of the questions are end to end: seconds from the start of the server process
to the answer. The bench takes no other time of its own.

`scan_timings` holds two scans. `start` is the start-up scan of the default start; a code query
never replaces it. `last` is the last finished scan: the code-index scan of the first code
query. A first definition answer does not wait for that scan, so the bench reads `last` only
after `session_info.code_index.state` has left `building`. When the first code query reuses the
index, `last` equals `start`. "First call search" measures the default call search. It can return
written calls, target not checked, while the Code index builds (AD-4479). A miss waits for Code.

```mermaid
sequenceDiagram
    participant B as make bench
    participant S as archkeel-mcp
    B->>S: initialize
    Note right of B: Initialize
    loop while the answer is "Snapshot pending" (every 0.2 s)
        B->>S: code_search {"text": name}
    end
    Note right of B: First definition
    B->>S: code_search {"text": name, "scope": "calls"}
    Note right of B: First call search
    loop while scan_timings.running is set or code_index.state is "building"
        B->>S: session_info
    end
    Note right of B: read start and last
```

| Value | What it measures |
|---|---|
| Initialize | the time to the answer of the MCP `initialize` request |
| First definition | the time to the first answer of `code_search {"text": name}`, sent right after initialize. The answer must name the definition `name`, else the bench stops. The cell names the `index_state` of the answers: `building` is a first answer from the project scan store (AD-4463), `complete` is the code index. A commit before AD-4463 gives no state; its answer waited for the code index |
| First call search | the time to the first answer of `code_search {"text": name, "scope": "calls"}`. While the index builds, this is written calls, target not checked |
| Startup check (start) | `start.startup_check_seconds`: the one `check-identity` core run of the start |
| Base scan (start) | `start.base_scan_seconds`: the Base layer of `scan --store`. The cell names the layer of the samples: `base_verification` or `base_discovery` |
| Startup check (code query) | `last.startup_check_seconds`: `not run` since AD-4463 Part B, because the query checks the inputs before the build. An earlier commit shows two `check-identity` runs |
| Base scan (code query) | `last.base_scan_seconds`: the Base layer of the code index, with its layer as above |
| Code scan | `last.code_scan_seconds`: all phases of the Code layer |
| Peak memory | the largest sum of resident memory of the server process tree, sampled every 0.1 s |
| Index on disk | the size of the files in the cache directory of the server after the session |
| Load 1 min | the 1-minute load average, the larger value of the start and the end of the session |

- `null` means "the stage did not run". It never means 0 s. The row shows `not run`.
- `last` equals `start`: the first code query reused the index. The code-query columns show `not run`.
- `error` names an unreadable timing line: `timings unreadable`. `outcome` `failed`: `scan failed`.
- A scan that still runs after 300 s: `no answer`.
- A commit without `scan_timings` shows `not available` in all stage columns. A commit without
  `start` shows `not available` in the two start columns.

## Fixed parameters

The tool `tools/bench/run.py` owns the parameters. Do not change them for one run: a changed
parameter starts a new history.

| Parameter | Value |
|---|---|
| Wheel | the release wheel of one commit, installed alone with `archkeel[mcp]` and Python 3.13 |
| Projects | ArchKeel, httpx, fd and immer, each at a pinned commit (`PROJECTS` in `tools/bench/run.py`) |
| Names | `locate_core`, `primitive_value_to_str`, `merge_exitcodes`, `getPlugin` |
| Modes | cold (empty cache), then warm (the cache of the cold session) |
| Runs | three rounds; each round runs each project cold, then warm |
| Limit | 300 s for each step |

Each comment of the history holds one measured commit. Its first line is a summary: the date, the
commit, the range of the load, and the ArchKeel cold first definition. The summary lines read as one
column over the commits. Then follow eight rows, one for each project and mode. A cell holds the
median of the three runs and, in brackets, the smallest and the largest value. A run without a value
names its reason and the count, for example `refused 1/3`.

## Rules of a session

1. The bench refuses to start while `cargo`, `rustc` or `gradle` runs.
2. The bench refuses to start while another bench holds the lock of its cache.
3. A build process during a session stops the bench. It prints no row. A `cargo` or `rustc` process
   under the server of the session is not a build: the core runs `cargo metadata` and
   `rustc --print sysroot` for Rust evidence (#3046).
4. `Snapshot pending` means "not ready yet". The client asks again after 0.2 s.
5. Any other error of the tool is a refusal. A refusal ends the session at once.
6. A project clone that is not clean at its pinned commit stops the bench.

## Rule for a change of `src/engine`

Each pull request that changes `src/engine` states the ArchKeel cold first definition of `make bench`
in its text: the median of `main` against the median of the branch. Measure both commits in one quiet
window. A rise of more than 10 % needs a decision of the owner before the merge.

## Rule for a comparison with another tool

A comparison with another tool counts only if one joint window measures both tools with alternating runs.
Use the same machine, the same project revisions and the same questions. Values from different days or
from different test programs do not count, also if each value is correct.

State the version of the other tool, the load and the differences between the two methods. Before you
publish a factor, check that each answer names the right definition.

## Run it

Warning: measure on a quiet machine. A build or a second measurement makes the values invalid.

1. Build the release wheel of the commit:
   `make bench-wheel BENCH_COMMIT=<sha>`.
2. Measure the wheel and print the Markdown rows:
   `make bench BENCH_COMMIT=<sha>`.
3. To add the rows to issue #3041 as a new comment, set `BENCH_PUBLISH=1` in step 2.

`make bench-wheel` builds as the CI wheel job builds: `cargo auditable build --release --locked
-p archkeel-core` in a worktree of the commit, with the version and the macOS deployment target of
`src/engine/hatch_build.py`. The wheel bundles that core and, from #2989 on, its third-party
notices. A prebuilt core gets no SBOM; the SBOM does not change what runs.
It builds in `CARGO_TARGET_DIR` when it is set. When `BENCH_BUILD_LOCK` names a directory, the
cargo steps wait until they can create it, so only one build runs on the machine.

`BENCH_WHEEL=<path>` measures a given release wheel instead. `BENCH_CACHE` (default
`~/.cache/archkeel-bench`) holds the project clones, the worktrees and wheels of
`make bench-wheel`, the server environments and the raw record of each session (`results/`).

## Known suspects

These places are suspected costs from a code reading. They are not measured. A change that targets
one needs its own measurement under the rule of
[CONTRIBUTING.md](../../CONTRIBUTING.md#a-behaviour-change-carries-its-decision) (10 % or more).

| Stage | Suspect | Where |
|---|---|---|
| Startup check | The repository inventory (`git ls-files`, `git status`, hash) runs several times for one cold `code_search`: once for the query, and in the core for each store. | `src/archkeel/explorer/publish/current_store.py`, `store_identity.rs` |
| Base scan, Code scan | Each record goes from typed data to JSON and is copied twice before it is written. | `store_publish.rs`, `base_store/mod.rs`, `relation_body.rs` |
| Base scan, Code scan | A location gets a JSON body and a SHA-256 for each site. | `location_index.rs` |
| Code scan | The Code index builds the body of a row before it sees that Base has the row. | `relations.rs` |
| Code scan | The Code index reads Base again from SQLite after Base was in memory. | `store_publish_code.rs` |
| Base scan | The owner file of each symbol is found by a linear search over all files. | `symbol_rows.rs` |
| Base scan, Code scan | The temporary `.building-*` store writes with `synchronous=FULL`. | `store_io.rs` |
| Base scan, Code scan | Base and the Code index run one after the other. | `store_publish.rs`, `store_publish_code.rs` |
| Base scan | The Rust `syn` pass runs on one thread over all crates. | `collectors/rust/src/tree.rs` |
| Code scan | The rust-analyzer queries use few threads, and the collector waits for the worker. | `collectors/rust/src/analyzer/` |
| Base scan | Java and Kotlin calls are collected in Base, but no stage 1 reader needs them (AD-4454). | the Java and Kotlin producers |
| Peak memory | The stage and the data structure that hold the peak are not known yet (#3040). | not located |
