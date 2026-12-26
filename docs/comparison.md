# ArchKeel, codebase-memory-mcp and Serena for coding agents

This page compares three local MCP servers. Each server gives a coding agent knowledge about an implementation.
It records the method, the versions, the raw numbers and the limits of the measurement.
Each statement has a measurement on this page or a linked source. An estimate is marked as an estimate.

## Navigation and direct paths · 19 December 2026

Installed wheels on macOS arm64 on the local merge of #2935 and #2936.
Compare `aace4390d` with `132e0c104`. The [data](comparison.json) under
`performance_update` give the commands, checksums, project commits, tool versions and sample sizes.
Each table below identifies the version that supplied its results.

### Project targets and caller sample

| Project | Sites before / now | Targets before | Targets now | Share | Direct paths | Unlinked | ArchKeel callers | Serena callers | CBM callers |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| httpx | 2739 / 2895 | 1735 | 1762 | 60.9% | 1762 | 1133 | 1/1 | 1/1 | 1/1 |
| click | 2808 / 4582 | 1315 | 2157 | 47.1% | 2133 | 2425 | 7/7 | 7/7 | 6/7 |
| fd | 2483 / 2483 | 780 | 780 | 31.4% | 780 | 1703 | 1/1 | 1/1 | 1/1 |
| log | 1219 / 1219 | 340 | 340 | 27.9% | 340 | 879 | 2/2 | 2/2 | 2/2 |
| immer | 6977 / 6977 | 822 | 1033 | 14.8% | 1033 | 5944 | 13/13 | 13/13 | 13/13 |
| tailwind-merge | 9718 / 9718 | 1328 | 2012 | 20.7% | 2012 | 7706 | 2/2 | 2/2 | 1/2 |
| archkeel | 117838 / 118387 | 26641 | 26861 | 22.7% | 26029 | 91526 | 17/17 | 17/17 | 16/17 |

Count recorded call sites once. A unique project target counts without a caller.
Direct paths count distinct relations returned by the Source path reader at depth one.
Both declarations and the call site need evidence. The count is a separate measurement.
Unlinked includes external and unknown targets. The wheel cannot split them reliably.
The Rust reference identified 631 standard library calls and 167 dependency calls among
922 previously open methods. These are sample counts. A missing definition alone proves neither.
Collection gaps remain separate. No equivalent project denominator exists for Serena or CBM.

The last three columns use the same named callers per target. The six target definitions
appear below. ArchKeel adds the 17 production callers of `locate_core` in `src/archkeel`.
CBM reports names. Serena reports references. Match those references to known call lines.
In fd and log, all 82 previously linked method sites now have direct paths. Six more match
the reference. None of the 88 checked targets points to a different declaration. The other
20 of 108 internal method calls stay open. This selected sample cannot establish precision.
Python now records more sites in nested bodies. TypeScript follows immutable function
values with a single implementation. A property type alone leaves the call open.

### Startup from installed tools

Each timing cell gives seconds from launch through the first definition with an empty store,
seconds through the first definition after restart and warm search latency in milliseconds.
The last columns give the candidate Base and Code total and the largest child RSS in decimal MB.

| Project | Earlier wheel | Current wheel | Serena | CBM | Base + Code MB | RSS MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| httpx | 1.32 / 0.60 / 4.2 | 1.32 / 0.59 / 4.3 | 2.10 / 0.81 / 106.8 | 0.69 / 0.17 / 12.8 | 11.2 | 174.7 |
| click | 1.64 / 0.59 / 5.5 | 1.65 / 0.59 / 5.8 | 1.94 / 0.79 / 104.9 | 0.79 / 0.16 / 13.8 | 16.3 | 236.1 |
| fd | 1.95 / 0.70 / 4.2 | 1.95 / 0.71 / 4.3 | 1.24 / 1.01 / 105.2 | 0.80 / 0.16 / 12.7 | 7.9 | 326.7 |
| log | 3.20 / 0.70 / 6.0 | 3.19 / 0.70 / 6.1 | 3.39 / 1.09 / 104.8 | 0.80 / 0.16 / 13.6 | 5.5 | 345.0 |
| immer | 1.17 / 0.60 / 6.8 | 1.16 / 0.61 / 6.8 | 1.01 / 0.67 / 104.4 | 0.76 / 0.16 / 12.5 | 14.0 | 193.6 |
| tailwind-merge | 1.85 / 0.65 / 6.6 | 1.78 / 0.60 / 6.1 | 0.99 / 0.69 / 106.1 | 0.71 / 0.16 / 12.9 | 24.6 | 445.8 |
| archkeel | 20.29 / 1.88 / 44.9 | 17.90 / 1.67 / 44.6 | 2.12 / 0.92 / 105.0 | 3.99 / 0.16 / 12.9 | 306.6 | 3607.9 |

Run five alternating wheel pairs on one host. Use a fresh clone for each cold start.
Keep the earlier same-day Serena and CBM runs on the same project commits.
Restart on that store. Repeat the same query five times. Report medians. Exclude installation,
wheel builds and cloning. The Cargo guard refuses build requests. No compiler facts were requested.
All timed replies included the target. For Immer, ArchKeel returned its definition third,
after two test results. Serena used the target file. CBM used a name filter.
The tools do different work before the first answer. See `identity_trace` and `store_phases` for timing boundaries.

## Static call navigation · 19 December 2026

The installed wheel at `ac8836bdc` adds a navigation count to the local merge of #2936 and #2935.
The [measurement data](comparison.json) give the wheel checksum, inputs, lines and timings.
No project build or compiler-facts request ran. The comparison reuses the same Serena and CBM
caller results on identical input commits. The new count changes no target or verdict.

| Language | Project | Target | Known callers | ArchKeel | Serena | CBM | ArchKeel sites |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Python | httpx | `Client/_send_handling_auth` | 1 | 1 | 1 | 1 | 1/1 |
| Python | click | `_split_opt` | 7 | 5 | 7 | 6 | 6/8 |
| Rust | fd | `construct_config` | 1 | 1 | 1 | 1 | 1/1 |
| Rust | log | `set_logger_inner` | 2 | 0 | 2 | 2 | 0/2 |
| TypeScript | immer | `isDraftable` | 13 | 13 | 13 | 13 | 14/14 |
| TypeScript | tailwind-merge | `getGroupRecursive` | 2 | 2 | 2 | 1 | 2/2 |
| **Total** | | | **26** | **22** | **26** | **24** | **24/28** |

Count each named production caller once per target. Group anonymous callbacks with the enclosing named function.
Include recursion and conditional source. Exclude imports and tests. Match Serena references to the known call lines
and CBM names to the file and function. CBM gives no call line. This sample measures recall for six targets.
It cannot establish precision or project-wide recall.

- Click misses `core.py:1395` and `:2950`. The Python call visitor skips nested functions
  and lambdas. These sites are absent even from `code_search(scope="calls")`.
- In log, the scan records `src/lib.rs:1454` and `:1512`. Both have conditional compilation
  attributes. The collector leaves the targets open because an attribute can remove the call.
- Serena found all 28 lines. CBM returned a file node for Click's nested `normalize` and omitted
  recursion in tailwind-merge. The sample gives no evidence of a general TypeScript deficit.

### Static targets across the inventory

| Project | Static / recorded | Share | Unlinked | Static / recorded in source directory | Share |
| --- | ---: | ---: | ---: | ---: | ---: |
| httpx | 1735/2739 | 63.3% | 1004 | 411/912 | 45.1% |
| click | 1291/2808 | 46.0% | 1517 | 464/935 | 49.6% |
| fd | 765/2483 | 30.8% | 1718 | 234/1481 | 15.8% |
| log | 234/1219 | 19.2% | 985 | 198/963 | 20.6% |
| immer | 822/6977 | 11.8% | 6155 | 349/627 | 55.7% |
| tailwind-merge | 1328/9718 | 13.7% | 8390 | 345/439 | 78.6% |
| **Total** | 6175/25944 | 23.8% | 19769 | 2001/5357 | 37.4% |

The whole inventory includes tests and all scanned languages. The source directory is `httpx/`
for httpx, `packages/tailwind-merge/src/` for tailwind-merge and `src/` elsewhere. This path filter
can include inline tests. Missing files and calls outside the inventory have no denominator.
These shares measure coverage of recorded calls. External targets can remain unlinked.
Serena references and CBM caller names give no equivalent whole-project denominator.

### Why calls lack a link

For each source file, read every page of `code_search(scope="calls", text="", file=PATH, answer="complete")`.
On versions before the `answer` option, omit it.
The number of unlinked rows matched the inventory for each source directory. The table shows the
most frequent reported reason. A reason describes a limit of the scan. It cannot establish that a
different tool found the target.

| Language | Unlinked in source directories | Leading reason | Calls |
| --- | ---: | --- | ---: |
| Python | 972 | receiver has no stable annotation or sole local binding | 309 (31.8%) |
| Rust | 2012 | Method dispatch is outside local function resolution | 922 (45.8%) |
| TypeScript | 372 | the declaration is not in the index | 253 (68.0%) |

The Python receiver is the object before the dot in a method call. Rust method dispatch
also needs the receiver type. TypeScript targets outside the index can include library code.
These counts exclude the two Click sites that the collector never recorded.

### Static targets and evidence

`coverage.statically_resolved_calls` counts calls with one accepted static declaration.
Of 6175 such links, 6013 carry `source_candidate` and 162 carry `resolved`.
The evidence label stays on each call. A static link does not establish runtime dispatch.
See [AD-4441](architecture/decisions/ad-4441-count-static-targets-separately.md).

- A `resolved` link meets the language collector's rule for a single target. For example,
  Click links `Option.get_help_extra` at `src/click/core.py:4024` to `_split_opt`.
- A `source_candidate` is a navigation link. In fd, rust-analyzer links `construct_config(opts)`
  at `src/main.rs:112` to line 252. This run requested no rustc call evidence.
- The TypeScript collector marks even a known signature target as partially resolved.
  The report shows a candidate for both Immer's `isDraftable(base)` and the recursive
  call in tailwind-merge at `class-group-utils.ts:108`. A signature alone cannot establish
  which implementation runs in general. See [AD-3627](architecture/decisions/ad-3627-use-compiler-signatures-for-typescript-navigation.md).

### First answer on Rust projects

Seconds from process launch to the target definition, empty index / unchanged restart.
Each cell gives the medians of three pairs. Use a fresh clone per pair and server,
restart on the same path and rotate the server order. CBM indexes on the first launch.
Serena uses rust-analyzer with Cargo checks blocked. OS caches can be warm.

| Project | ArchKeel | Serena | CBM |
| --- | ---: | ---: | ---: |
| fd | 2.06 / 0.69 | 1.09 / 0.94 | 0.78 / 0.17 |
| log | 3.22 / 0.69 | 1.09 / 1.02 | 0.79 / 0.17 |

### ArchKeel repository startup from the wheel

| Store at launch | MCP initialized | Ready | First answer from launch | First answer after init | Warm search |
| --- | ---: | ---: | ---: | ---: | ---: |
| Empty | 0.36 s | 8.83 s | 20.69 s | 20.31 s | 45.1 ms |
| Unchanged | 0.37 s | 1.16 s | 1.85 s | 1.49 s | 45.8 ms |

Use the same clean checkout of `ac8836bdc` for all sessions. Run the installed
`archkeel-mcp --root PATH --system --config src/archkeel/archkeel.toml` from that checkout.
Poll `session_info` until ready, then run `code_search(text="locate_core")` six times.
Each column gives a median across three processes or 15 repeat searches. Use a fresh
`XDG_CACHE_HOME` per empty-store run. Restart three times with the first store unchanged.
OS caches can be warm. The first search also opens or prepares the Code store.
The first store pair used 156.2 MB for Base and 142.7 MB for Code.

### Where cold start time goes

In a separate run, sample the installed core processes about every 0.1 s.
On ArchKeel, the Base scan ran for about 6.8 s before readiness.
The first code query triggered a second store scan of about 10.7 s.
This includes 3.5 s in Rust navigation. Do not add these times.
The same probe saw 1 Rust navigation worker on fd
(0.7 s) and 2 on log
(1.5 s combined). The unchanged restarts reused both stores.
This sample measures process lifetimes. It does not isolate database writes or CPU time.

### Repeat the wheel run

1. On macOS 27.2 arm64, install `archkeel-5.0.0.dev137+gac8836bdc-py3-none-macosx_11_0_arm64.whl` with the `mcp` extra in a fresh Python 3.11.12 environment.
   Use separate clean checkouts at the commits in the JSON file. Block project builds. Allow Cargo metadata.
2. Run `archkeel-mcp --root PATH --code`. Use `code_search` with the short target name and select the file and line.
   On versions with the `answer` option, set it to `complete` to get a snapshot.
   Request `call_paths` with the returned symbol and snapshot, direction `in` and depth 1.
   Read all pages of `check_index_coverage(scopes=["."])`. Sum file call counts and check unlinked totals
   against the snapshot. Check that static targets plus unlinked calls equal the recorded total.
3. In Serena 2.1.0, select the project language server. Run `find_symbol` and `find_referencing_symbols`
   with the target path and name. Convert zero-based lines to one-based lines.
4. In codebase-memory-mcp 0.12.1, run `index_repository` in full mode, `check_index_coverage`,
   `search_graph` with the exact name and `trace_path` on the qualified name with direction `inbound` and depth 1.

## Earlier comparison · 18 December 2026

The earlier baseline (`51df86f73`, 18 December 2026) measures five repositories across Python, Rust, TypeScript and Dart.
ArchKeel found 25 of 36 selected production call sites and all 39 first-party imports.
Serena returned all 36 sites. CBM returned 35 caller names and 37 of 39 modules. Only ArchKeel answered Q5.
ArchKeel had the lowest warm medians on Q1–Q4 across all five inputs (1.2–14.4 ms).
On the large ArchKeel repository (`Self`), this version built fresh snapshots each session (~32 s).

| What the agent gets | ArchKeel | codebase-memory-mcp (CBM) | Serena |
| --- | --- | --- | --- |
| Definitions with path and line | Yes | Yes | Yes |
| Callers of a function | Yes, with call-site line and resolution kind | Yes, caller names without the call-site line | Yes, with the referencing line (LSP) |
| Module imports | Yes, as a graph | Yes, as imported symbols | Text search only |
| Coverage of a file or directory, missing evidence | Yes, per file, with gap causes | Best-effort signal: "no recorded issue does not prove completeness" | No |
| Owner component of a module, contract rules | Yes | No | No |
| Permission check for a dependency, verdict | Yes: PASS, CONDITIONAL PASS, FAIL or UNKNOWN | No | No |
| Interface operations and member access | Yes, from the contract grants | No | No |
| Missing evidence reported as UNKNOWN | Yes | No verdict model | No verdict model |
| Callers found, ArchKeel repository (truth: 17) | 9 linked, plus an `unlinked_calls` gap | 17 (one with a wrong caller name) | 17 |
| Callers found, five inputs (truth: 36) | 25 | 35 caller names | 36 |
| Warm query latency, median, HTTPX | 1.2–3.3 ms | 13.4–16.6 ms | 109.9–125.3 ms |
| Warm query latency, median, ArchKeel repository | 1.8–14.4 ms (370.1 ms for the contract question) | 15.8–44.8 ms | 109.6–257.7 ms |
| First answer on `51df86f73`, ArchKeel repository | 31.8 s after init (32.2 s from launch) | 4.0 s after init (4.4 s from launch) | 2.5 s after init (3.0 s from launch) |
| Languages | Rust, TypeScript, Python, Dart | 165, from its [README](https://github.com/DeusData/codebase-memory-mcp) | Over 40 through language servers, from its [README](https://github.com/oraios/serena) |
| License | MIT | MIT | GPL-3.0-or-later |

At `51df86f73`, ArchKeel was fastest on warm Q1–Q4 queries after `#2906` cached session freshness for 2 s and `#2917`
indexed declaration lines in `code_search`. It was slowest on cold start for `Self` because each
new session built fresh snapshots. It is the only server that answers "may this module use that one?"
and turns missing evidence into `UNKNOWN`. Serena finds the most complete reference lists because it
asks a language server.

## Why these two tools

- **codebase-memory-mcp** (CBM). The team measured it before in
  [issue #2652](https://github.com/rapiddweller/archkeel/issues/2652). It builds a local code graph and
  answers through MCP. It is the nearest tool in scope: symbols, calls, imports, coverage signals and Cypher queries.
- **Serena** ([oraios/serena](https://github.com/oraios/serena)). It is a widely used MCP server
  (about 32,000 GitHub stars in December 2026) that gives agents symbol-level retrieval through
  language servers. It represents the other common approach: ask the compiler front end instead of
  building an own graph.
- Not selected: [code-graph-rag](https://github.com/vitali87/code-graph-rag) builds an own code graph,
  as CBM does, so it adds less contrast. It also has fewer users (about 5,500 stars).
  Sourcegraph Cody moved to a private repository
  ([public snapshot](https://github.com/sourcegraph/cody-public-snapshot)), so a pinned local run is not possible.

## Setup (`51df86f73`)

| Item | Value |
| --- | --- |
| Machine | Apple M5 Pro, 48 GiB, macOS 27.2 (`26B123`). Shared machine, one-minute load average 4.08–9.76 (median 5.77) across 45 runs. |
| ArchKeel | `5.0.0.dev55+g51df86f73`, core built at commit `51df86f730e6a9eab862eff44b53ed06ae56b449` with `make core` (core SHA-256 `e530ca9be85278774680621d76356408758b47215b4a99af5d68a3f7ff71e85a`) |
| CBM | `codebase-memory-mcp 0.12.1`, prebuilt binary |
| Serena | `serena-agent==2.1.0` through `uvx --python 3.12`, LSP backend (`pyright==1.1.403`, `rust-analyzer`, `typescript-language-server`, Dart SDK LSP `3.7.1`) |
| MCP client | Python `mcp` 2.3.0 on Python 3.11.12, standard input and output, three paired sessions per cell |
| Repository 1 (Python) | [encode/httpx](https://github.com/encode/httpx/tree/e347fb5e93b91f7cf63a575f595f33db8d90fe20) at `e347fb5e93b91f7cf63a575f595f33db8d90fe20`, 125 tracked files (60 Python) |
| Repository 2 (Mixed) | ArchKeel (`Self`) at `51df86f730e6a9eab862eff44b53ed06ae56b449`, 4,923 tracked files (1,383 Rust, 940 Python, 273 TypeScript, 143 Dart) |
| Repository 3 (Rust) | [sharkdp/fd](https://github.com/sharkdp/fd/tree/d5e53849ce96ee1dd8a9a8daa50942bc820d7811) at `d5e53849ce96ee1dd8a9a8daa50942bc820d7811`, 61 tracked files |
| Repository 4 (TypeScript) | [immerjs/immer](https://github.com/immerjs/immer/tree/f7ed8c8f61d4bff2b91ad4876dcd36b4514ed8bc) at `f7ed8c8f61d4bff2b91ad4876dcd36b4514ed8bc`, 174 tracked files |
| Repository 5 (Dart) | [dart-lang/args](https://github.com/dart-lang/args/tree/7a2dfb528768f0a2e5680f711dbfb948f1d6c255) at `7a2dfb528768f0a2e5680f711dbfb948f1d6c255`, 40 tracked files |

### Server commands

```sh
archkeel-mcp --root <repo> --code                                         # HTTPX, fd, Immer, args
archkeel-mcp --root <repo> --system --config src/archkeel/archkeel.toml   # ArchKeel repository (Self)
codebase-memory-mcp                                                       # then index_repository(repo_path, mode="full")
uvx --python 3.12 --from serena-agent==2.1.0 serena start-mcp-server \
  --project <repo> --context agent --agent-interface tools --enable-web-dashboard false
```

Leave `ARCHKEEL_ALLOW_BUILD` unset. The `fd` run measures Rust navigation without a Cargo build.
Use a fresh clone path for each cold CBM and Serena session so neither server reuses an existing cache.
Serena detected Rust as the only language of the ArchKeel repository in earlier runs. Set `languages: [python]`
in `.serena/project.yml` for `Self`, and select the question language (`rust`, `typescript`, `dart`) for
`fd`, `Immer` and `args`.
The first TypeScript input, `sindresorhus/ky`, failed twice with `TS6053` for `@sindresorhus/tsconfig`,
including after installation. The measurements use Immer instead.

## The five agent questions

| Input | Q1 and Q2 symbol | Q1 truth | Q2 production callers truth | Q3 source and module truth | Q4 scope |
| --- | --- | --- | --- | --- | --- |
| HTTPX | `Client.send` (Q1); `Client._send_handling_auth` (Q2) | `httpx/_client.py:879` (and `AsyncClient.send`) | 1 caller (`Client.send:914`) | `httpx/_client.py`: 12 modules | `httpx/_transports` |
| Self | `locate_core` | `src/archkeel/exchange/core_binary.py:78` | 17 calls in 17 functions (16 in `src/`, 1 in `tools/`), plus 8 in tests | `src/archkeel/explorer/mcp/server.py`: 17 modules (2 function-local) | `src/archkeel/explorer/mcp` |
| fd | `construct_config` | `src/main.rs:252` | 1 caller (`src/main.rs:112`) | `src/output.rs`: 5 modules | `src/filter` |
| Immer | `isDraftable` | `src/utils/common.ts:46` | 14 calls in `src/` | `src/utils/common.ts`: 1 module (`../internal`) | `src/utils` |
| args | `_isLetterOrDigit` | `lib/src/parser.dart:368` | 3 calls (`lib/src/parser.dart`: 145, 182, 377) | `lib/src/parser.dart`: 4 modules | `lib/src` |

Self also asks Q5: does the contract allow `shell-mcp` to use `shell-exchange`?
Truth comes from `grep` and Python's `ast` module on the pinned commits, and from inspection of tracked
`src` and `lib` files for Rust, TypeScript and Dart.

### Tool calls

| ID | ArchKeel | CBM | Serena |
| --- | --- | --- | --- |
| Q1 | `code_search(text)` | `search_graph(project, name_pattern="^<symbol>$")` | `find_symbol(name_path_pattern)` |
| Q2 | `call_paths(symbol, snapshot, direction="in", depth=1)` | `trace_path(project, function_name=<qualified name>, direction="inbound", depth=1)` | `find_referencing_symbols(name_path, relative_path)` |
| Q3 | `query_graph("MATCH (a:Module)-[r:IMPORTS]->(b) WHERE a.qualified_name = … RETURN DISTINCT b.qualified_name")` | `query_graph(project, "MATCH (a)-[r:IMPORTS]->(b) WHERE a.file_path = … RETURN DISTINCT b.file_path, b.qualified_name")` | `search_for_pattern(substring_pattern, relative_path)` |
| Q4 | `check_index_coverage(scopes=[…])` | `check_index_coverage(project, scopes=[…])` | `list_dir(relative_path, recursive=True)` |
| Q5 | `relationship_review(consumer="shell-mcp", provider="shell-exchange", compact=true)` | No tool | No tool |

CBM answered `trace_path("_send_handling_auth")` with "ambiguous" and two candidates. The timed run uses the qualified name.

## Recall and coverage

Count production calls by file and line. Check Python with `ast`. For the other inputs,
inspect each occurrence of the call in tracked `src` or `lib` files. Exclude declarations and tests.
Count distinct first-party modules from the written imports. Check Q4 paths with `git ls-files`.
Time the first page. Follow Q1–Q4 cursors outside the timing and check the returned totals.
Exclude the Q2 seed.

| Input | ArchKeel Q2 sites | CBM Q2 names | Serena Q2 sites | ArchKeel / CBM Q3 modules | ArchKeel Q4 paths |
| --- | ---: | ---: | ---: | --- | --- |
| HTTPX | 1/1 | 1 | 1/1 | 12/12 · 12/12 | 6/6 partial |
| Self | 9/17 | 17 | 17/17 | 17/17 · 15/17 | 7 partial, 1 excluded |
| fd | 1/1 | 1 | 1/1 | 5/5 · 5/5 | 4/4 partial |
| Immer | 14/14 | 13 | 14/14 | 1/1 · 1/1 | 4/4 partial |
| args | 0/3 | 3 | 3/3 | 4/4 · 4/4 | 10/10 partial |

CBM gives no call-site lines. Immer has two calls in `walkValue`. The 13 names cannot prove 14 sites.
On Self, one CBM caller name is `contract.py.__file__` instead of `contract_handlers.contract_edit`, and
tests are excluded by default. CBM missed the 2 function-local imports in Self Q3 (`publish.target` and
`exchange.core_json`). Group CBM symbols by their source module for Q3.
Serena's text search exposed the imports across all five inputs (18 lines for Self, 12 for HTTPX, 5 for
fd, 1 for Immer, 5 including `dart:collection` for args). It did not resolve module identities.
CBM reported `no_recorded_issue` ("best-effort signal only") for each scope. Serena listed the paths.
Neither result proves coverage.

What changed on ArchKeel `51df86f73`:

- **HTTPX Q4:** 6 files with status `partial`: 5 `collection_gap` (`star_import` and `escaped_write`) and 1 `unlinked_calls` (`base.py`).
- **Self Q2:** 9 of 17 linked (`resolved`). The 8 others are not listed, and the answer carries `unlinked_calls` and `partial_or_unknown_call_coverage`. Five sit behind function-local imports (`callee is a local binding`: 4 in `session.py`, 1 in `review/identity.py`), 1 is outside the configured Python root (`tools/self_check_gate.py:269`), and 2 sit in files with incomplete call coverage (`mcp/contract.py:64`, `core_explorer_identity.py:413`).
- **Self Q4:** 8 entries: 7 `partial` (3 `part_coverage_incomplete`, 3 `unlinked_calls`, 1 `collection_gap` in `session.py`) and 1 `excluded` (`not_selected` for `.archkeel.json`).
- **Self Q5:** Grant `shell-mcp` → `shell-exchange`, `51` underlying sites (`50 covered`, `1 undecided`, `0 findings`, `4 coverage gaps`). The first page returns `6` relationships (`omitted_relationships: 45`).
- **fd Q2:** 1 of 1 (`fd_find.fd_find.run` at `src/main.rs:112`, `source_candidate` from `rust-analyzer 0.0.372`). In the earlier baseline this site was unresolved (`0/1`). `#2907` fixed Rust navigation without a Cargo build.
- **Immer Q2:** 14 of 14 production sites (plus 1 test site `__tests__/isDraftable.js:6`), including `objectTraps.get` at `src/core/proxy.ts:143` which was missed in the earlier baseline (`13/14`).
- **args Q1, Q2 and Q4:** `#2883` published Dart definitions and written calls. ArchKeel now finds `_isLetterOrDigit` at `lib/src/parser.dart:368` in Q1 (earlier a miss) and reports all 10 `lib/src` files as `partial` in Q4 (9 `unlinked_calls`, 1 `part_coverage_incomplete`, earlier `10/10 unknown`). `call_paths` still returns `0/3` linked callers (`unresolved`, `no Dart call resolver ran`); `code_search(text="_isLetterOrDigit", scope="calls")` lists all 3 written call lines.

## Latency (`51df86f73`)

### First Q1 response in seconds

Each cell gives the median of three sessions: **after initialization / from process launch**.
Include `index_repository(mode="full")` for CBM and the `session_info` wait for `scan_state=ready` on Self
(median `wait_ready` 14.82 s).
Use a fresh clone path for each cold CBM and Serena session. ArchKeel builds a new snapshot each session.
The operating system and toolchain caches can be warm.

| Input | ArchKeel | CBM | Serena |
| --- | ---: | ---: | ---: |
| HTTPX | 0.56 / 0.94 | 0.56 / 0.97 | 0.51 / 1.04 |
| Self | 31.79 / 32.19 | 3.99 / 4.40 | 2.47 / 3.03 |
| fd | 1.19 / 1.56 | 0.69 / 1.09 | 0.55 / 1.05 |
| Immer | 0.90 / 1.29 | 0.67 / 1.07 | 0.74 / 1.28 |
| args | 0.21 / 0.61 | 0.58 / 0.98 | 1.22 / 1.74 |

CBM spent 0.55 s (`HTTPX`), 3.97 s (`Self`), 0.67 s (`fd`), 0.65 s (`Immer`) and 0.57 s (`args`) in `index_repository`.

### Warm calls in milliseconds

Each run opens one stdio session and calls each question 15 times. "Median" is the median of calls 2–15.
"p95" is the 95th percentile of all 15 calls (rank 14 of 15). Three sessions per row.
Each cell gives **median of run medians / largest p95**. This small sample does not describe rare delays.

| Input | Server | Q1 | Q2 | Q3 | Q4 | Q5 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| HTTPX | ArchKeel | 1.7 / 2.4 | 1.2 / 1.6 | 3.3 / 4.0 | 1.9 / 2.3 | — |
| | CBM | 13.4 / 16.1 | 15.4 / 15.9 | 16.6 / 17.1 | 15.5 / 15.9 | — |
| | Serena | 119.6 / 129.4 | 118.3 / 132.3 | 125.3 / 129.9 | 109.9 / 111.8 | — |
| Self | ArchKeel | 8.7 / 9.9 | 1.8 / 2.2 | 3.5 / 4.3 | 14.4 / 15.4 | 370.1 / 601.0 |
| | CBM | 16.1 / 16.6 | 15.8 / 16.6 | 44.8 / 46.8 | 15.8 / 16.1 | — |
| | Serena | 257.7 / 403.5 | 245.5 / 274.6 | 123.4 / 128.2 | 109.6 / 110.9 | — |
| fd | ArchKeel | 1.5 / 2.1 | 1.3 / 1.5 | 3.5 / 4.6 | 2.0 / 2.3 | — |
| | CBM | 15.5 / 16.3 | 14.2 / 16.0 | 13.6 / 16.5 | 14.3 / 15.8 | — |
| | Serena | 113.3 / 122.4 | 112.6 / 113.8 | 126.4 / 133.1 | 110.5 / 110.8 | — |
| Immer | ArchKeel | 2.8 / 3.8 | 2.3 / 2.7 | 3.5 / 26.1 | 2.1 / 2.7 | — |
| | CBM | 14.0 / 16.2 | 14.5 / 15.9 | 15.2 / 16.5 | 12.7 / 15.8 | — |
| | Serena | 121.9 / 124.3 | 126.3 / 133.1 | 123.6 / 128.2 | 110.3 / 111.2 | — |
| args | ArchKeel | 1.4 / 2.7 | 1.2 / 2.2 | 4.4 / 6.7 | 1.4 / 2.3 | — |
| | CBM | 15.8 / 17.9 | 15.4 / 16.2 | 15.5 / 16.1 | 15.5 / 15.8 | — |
| | Serena | 112.8 / 116.0 | 115.7 / 122.9 | 123.5 / 127.9 | 109.9 / 110.7 | — |

Serena answers `list_dir` in about 110 ms across all five inputs. That value looks like a fixed overhead
for each call (estimate, not profiled).
ArchKeel warm latencies dropped from 35–39 ms (`HTTPX`) and 238–289 ms (`Self`) in the initial
baseline to 1.2–3.3 ms and 1.8–14.4 ms because `#2906` caches repository freshness for 2 s inside a
session and `#2917` indexes declaration rows (`element_decl`) for `code_search`.
CBM keeps its index in `~/.cache/codebase-memory-mcp` between sessions. ArchKeel builds its snapshot in
each new session. Serena keeps a cache in `.serena/` in the project.

## Earlier baselines (17 December 2026)

Two earlier runs on the same Apple M5 Pro recorded pre-optimization `main` behavior before `#2883`,
`#2903`, `#2906`, `#2907` and `#2917`:

1. **Initial Python baseline (`d0f4d2d9b` / `f932d290dd`, load average 7–9):**
   Warm medians on HTTPX were 35–39 ms (ArchKeel), 13–14 ms (CBM) and 104–116 ms (Serena).
   Warm medians on ArchKeel (`Self`) were 238–289 ms and 602 ms for Q5 (ArchKeel), 12–48 ms (CBM) and 105–244 ms (Serena).
   First answer on `Self` took 28–31 s for ArchKeel (15.2–17.0 s to `ready`, 12.1–15.5 s first `code_search`),
   4.46 s for CBM first index, and 0.45–0.79 s (`find_symbol`) / 2.45–2.48 s (first reference query) for Serena.
2. **Four-language baseline (`fd9a64868`, load average 74–157):**
   ArchKeel found 24 of 36 production calls (`1/1` HTTPX, `10/17` Self, `0/1` fd, `13/14` Immer, `0/3` args with Q1 miss)
   and all 38 first-party imports. Under 74–157 load, first Q1 took 113.11 / 114.05 s on `Self` and warm Q1–Q4 took
   819–1,210 ms (`Q5` 2,501 ms), traced to per-call `git status` and file digest checks cached for 2 s by `#2906`.
   [Issue #2652](https://github.com/rapiddweller/archkeel/issues/2652) measured older builds with other
   questions: ArchKeel 50–1,742 ms and CBM 14–178 ms. Those numbers do not compare directly with these tables.

## What this does not show

- One machine, shared with other work. Ambient load can move the numbers by tens of percent (estimate).
- The five inputs have one selected caller question each. They do not establish language-wide recall.
- Answer completeness has five questions. It is a spot check, not a recall study.
- Token cost of the answers was not measured. ArchKeel answers are larger because they carry coverage and gaps.
- Serena can also edit code. This comparison covers only what an agent can find out.

## Reproduce the earlier baseline

1. Clone HTTPX and check out `e347fb5e93b91f7cf63a575f595f33db8d90fe20`.
2. Clone ArchKeel (`Self`) and check out `51df86f730e6a9eab862eff44b53ed06ae56b449`.
3. Use a separate checkout at `51df86f730e6a9eab862eff44b53ed06ae56b449` for the server.
4. Build the server with `make core` and `uv sync --locked --extra mcp`.
5. Install CBM 0.12.1 from its [releases](https://github.com/DeusData/codebase-memory-mcp/releases).
6. Clone `sharkdp/fd`, `immerjs/immer` and `dart-lang/args` at the pinned commits above.
7. Run three sessions per input with the server commands and tool calls on this page, using fresh clones for each cold CBM and Serena run.

For timing and recall checks:

1. Start one timer before `stdio_client` and another after `initialize`. Stop both at the first Q1 reply.
2. Set `wait_ready` for Self. For CBM, call `index_repository` with `mode="full"` as the ready step.
3. Use the `project` from that reply for CBM queries. Search with `name_pattern="^<symbol>$"`.
4. For ArchKeel Q2, pass the Q1 `snapshot` and the matching definition `id` as `symbol` in the same session.
   HTTPX uses `httpx._client.Client._send_handling_auth` from the `send` results.
5. Follow `next_cursor` with the original arguments and `cursor`. Check the item count against `total_returned_by_scan`.
6. Record missing definitions and tool errors separately. A fast miss is not a successful first answer.

<details>
<summary>MCP timing harness (Python, 70 lines)</summary>

```python
"""usage: bench.py <server.json> <calls.json> <out.json> [repeats]

server.json: {"command": str, "args": [str], "cwd": str,
              "ready": {"tool": str, "args": {}} | null, "wait_ready": bool}
calls.json:  [{"id": str, "tool": str, "args": {}}]; "$snapshot" takes the last answer's snapshot.
"""
import asyncio, json, statistics, sys, time

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


def text_of(result):
    return "\n".join(getattr(c, "text", "") or "" for c in result.content or [])


async def main():
    server = json.load(open(sys.argv[1]))
    calls = json.load(open(sys.argv[2]))
    repeats = int(sys.argv[4]) if len(sys.argv) > 4 else 15
    params = StdioServerParameters(command=server["command"], args=server["args"], cwd=server.get("cwd"))
    out, state = {"calls": []}, {}
    async with stdio_client(params) as (read, write):
        async with ClientSession(read, write) as session:
            await session.initialize()
            if server.get("ready"):
                start = time.perf_counter()
                await session.call_tool(server["ready"]["tool"], server["ready"]["args"], read_timeout_seconds=1800)
                out["ready_s"] = time.perf_counter() - start
            if server.get("wait_ready"):
                start = time.perf_counter()
                while json.loads(text_of(await session.call_tool("session_info", {}))).get("scan_state") != "ready":
                    await asyncio.sleep(0.1)
                out["wait_ready_s"] = time.perf_counter() - start
            for call in calls:
                args = {k: state.get(v[1:], v) if isinstance(v, str) and v.startswith("$") else v
                        for k, v in call["args"].items()}
                times, first = [], None
                for _ in range(repeats):
                    start = time.perf_counter()
                    result = await session.call_tool(call["tool"], args, read_timeout_seconds=600)
                    times.append((time.perf_counter() - start) * 1000)
                    first = text_of(result) if first is None else first
                try:
                    state["snapshot"] = json.loads(first)["snapshot"]
                except (ValueError, KeyError, TypeError):
                    pass
                ordered = sorted(times)
                out["calls"].append({
                    "id": call["id"], "first_ms": times[0],
                    "median_ms": statistics.median(times[1:] or times),
                    "p95_ms": ordered[max(0, round(0.95 * len(times)) - 1)],
                    "answer": first,
                })
    json.dump(out, open(sys.argv[3], "w"), indent=1)


asyncio.run(main())
```

</details>
