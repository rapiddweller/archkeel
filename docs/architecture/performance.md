# Performance measurement: the method

This page states how ArchKeel measures the speed of the first code exploration through the MCP
server. It holds the method only. Every number, date and measured commit is in the pinned issue
[#3041](https://github.com/rapiddweller/archkeel/issues/3041)
([AD-282](decisions/ad-282-keep-plans-and-evidence-out-of-the-repository.md)).

## What a session measures

A session starts `archkeel-mcp --root <project>` (the default start) over stdio. It asks two
questions and reads the stage times from `session_info` `scan_timings` (issue #3039). The times of
the questions are end to end: seconds from the start of the server process to the answer. The
bench takes no other time of its own.

`scan_timings.last` holds one scan only, and it changes only when a scan finishes. The default
start makes the start-up scan. The first `code_search` makes the code-index scan, and that scan
replaces `last` when it finishes. A later query does not replace `last`. So the bench sends one
`session_info` beside each definition question and keeps the start-up scan from `last`. It reads
the code-index scan after the caller answer. No question waits for a read.

Warning: each read is work for the server. One `session_info` took about a quarter of a second on
the ArchKeel repository. The bench keeps at most one read in flight, beside the definition question.

```mermaid
sequenceDiagram
    participant B as make bench
    participant S as archkeel-mcp
    B->>S: initialize
    Note right of B: Initialize
    loop while the answer is "Snapshot pending"
        par
            B->>S: code_search {"text": name}
        and
            B->>S: session_info (at most one in flight)
            Note right of B: last is the start-up scan: keep it
        end
    end
    Note right of B: First definition
    B->>S: code_search {"text": name, "scope": "calls"}
    Note right of B: First caller
    loop until scan_timings.running is null
        B->>S: session_info
    end
    Note right of B: keep last (the code-index scan)
```

| Value | What it measures |
|---|---|
| Initialize | the time to the answer of the MCP `initialize` request |
| First definition | the time to the first answer of `code_search {"text": name}`, sent right after initialize |
| First caller | the time to the first answer of `code_search {"text": name, "scope": "calls"}` |
| Startup check, start | the start-up scan `startup_check_seconds`: the one `check-identity` core run of the start |
| Verification Base, start | the start-up scan `base_scan_seconds`: the Verification Base layer of `scan --store` |
| Startup check, code query | the code-index scan `startup_check_seconds`: two `check-identity` runs, before and after the publication |
| Discovery Base, code query | the code-index scan `base_scan_seconds`: the Discovery Base layer (`layer: base_discovery`) |
| Code scan | the code-index scan `code_scan_seconds`: all phases of the Code layer |
| Peak memory | the largest sum of resident memory of the server process tree, sampled every 0.1 s |
| Index on disk | the size of the files in the cache directory of the server after the session |
| Load 1 min | the 1-minute load average, the larger value of the start and the end of the session |

The bench tells the two scans apart by the `layer` of their `samples`. The code-index scan has a
`code` or `base_discovery` layer, or two `identity` checks. The start-up scan has one `identity`
check and the Verification Base.

- `null` means "the stage did not run". It never means 0 s. The row shows `not run`.
- No code-index scan seen: the first code query reused the index. The code-query columns show `not run`.
- Start-up scan not seen before the code-index scan replaced it: the start columns show `not captured`.
  This happens when no read beside the definition question came between the end of the start-up
  scan and the end of the code-index scan.
- `last.error` names an unreadable timing line: `timings unreadable`. `last.outcome` `failed`: `scan failed`.
- A scan that still runs after 300 s: `no answer`.
- A commit without `scan_timings` shows `not available`.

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
3. A build process during a session stops the bench. It prints no row.
4. `Snapshot pending` means "not ready yet". The client asks again after 0.2 s.
5. Any other error of the tool is a refusal. A refusal ends the session at once.
6. A project clone that is not clean at its pinned commit stops the bench.

## Run it

Warning: measure on a quiet machine. A build or a second measurement makes the values invalid.

1. Build the release wheel of the commit:
   `make bench-wheel BENCH_COMMIT=<sha>`.
2. Measure the wheel and print the Markdown rows:
   `make bench BENCH_COMMIT=<sha>`.
3. To add the rows to issue #3041 as a new comment, set `BENCH_PUBLISH=1` in step 2.

`make bench-wheel` builds as the CI wheel job builds: `cargo auditable build --release --locked
-p archkeel-core` in a worktree of the commit, with the version and the macOS deployment target of
`src/engine/hatch_build.py`. The wheel bundles that core and its third-party notices.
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
| Startup check | The repository inventory (`git ls-files`, `git status`, hash) runs several times for one cold `code_search`. | `src/archkeel/explorer/code/impact.py`, `src/archkeel/explorer/publish/current_store.py` |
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
