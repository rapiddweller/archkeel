# ArchKeel, codebase-memory-mcp and Serena for coding agents

This page compares three local MCP servers. Each server gives a coding agent knowledge about an implementation.
It records the method, the versions, the raw numbers and the limits of the measurement.
Each statement has a measurement on this page or a linked source. An estimate is marked as an estimate.

## Result first

The [four-language baseline](#four-language-baseline) adds Rust, TypeScript and Dart to the original Python runs.
ArchKeel found 24 of 36 selected production call sites and all 38 first-party imports.
Serena returned all 36 sites. CBM had the lowest warm medians. Only ArchKeel answered Q5.
The next table and the original latency tables use the earlier, less loaded machine.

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
| Callers found, ArchKeel repository (truth: 17) | 10 linked, plus an `unlinked_calls` gap | 17 (one with a wrong caller name) | 17 |
| Warm query latency, median, HTTPX | 35–39 ms | 13–14 ms | 104–116 ms |
| Warm query latency, median, ArchKeel repository | 238–289 ms (602 ms for the contract question) | 12–48 ms | 105–244 ms |
| Time to the first answer, ArchKeel repository | 28–31 s (system snapshot, then code index) | 4.5 s cold index | 0.5–0.8 s (2.5 s for the first reference query) |
| Languages | Rust, TypeScript, Python, Dart | 165, from its [README](https://github.com/DeusData/codebase-memory-mcp) | Over 40 through language servers, from its [README](https://github.com/oraios/serena) |
| License | MIT | MIT | GPL-3.0-or-later |

ArchKeel is the slowest server on the large repository. It is the only one of the three that answers
"may this module use that one?" and the only one that turns missing evidence into UNKNOWN.
CBM is the fastest. Serena finds the most complete reference lists because it asks a language server.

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

## Setup

| Item | Value |
| --- | --- |
| Machine | Apple M5 Pro, 48 GiB, macOS 27.2. Shared machine, load average 7–9 during the runs. |
| ArchKeel | `4.0.2.dev1278+g96dd21d79`, core built at commit `d0f4d2d9b` with `make core` (core SHA-256 starts with `7e05b82c37a33b20`) |
| CBM | `codebase-memory-mcp 0.12.1`, prebuilt binary |
| Serena | `serena-agent==2.1.0` through `uvx --python 3.12`, LSP backend, Pyright for Python |
| MCP client | Python `mcp` 2.3.0, standard input and output, one session for each run |
| Repository 1 | [encode/httpx](https://github.com/encode/httpx) at `e347fb5e93b91f7cf63a575f595f33db8d90fe20`, 60 Python files |
| Repository 2 | ArchKeel at `f932d290dd14d12897e51c06d2c8a276e065a9df`, 4,800 tracked files (1,286 Rust, 932 Python, 271 TypeScript, 143 Dart) |

The published `main-build` wheel on 17 December 2026 was `4.0.2.dev1210` (1 December). It does not have
`archkeel-mcp --code`, so the measurement uses a core built from the current source.

### Server commands

```sh
archkeel-mcp --root <repo> --code                                         # HTTPX
archkeel-mcp --root <repo> --system --config src/archkeel/archkeel.toml   # ArchKeel repository
codebase-memory-mcp                                                       # then index_repository(repo_path, mode="full")
uvx --python 3.12 --from serena-agent==2.1.0 serena start-mcp-server \
  --project <repo> --context agent --agent-interface tools --enable-web-dashboard false
```

Serena detected Rust as the only language of the ArchKeel repository. Its first answer refused the
Python file as an ignored path. The runs below set `language_servers: [python]` in `.serena/project.yml`.

## The five agent questions

| ID | Question | HTTPX truth | ArchKeel repository truth |
| --- | --- | --- | --- |
| Q1 | Where is this function defined? | `Client.send`: `httpx/_client.py:879` (and `AsyncClient.send`) | `locate_core`: `src/archkeel/exchange/core_binary.py:62` |
| Q2 | Who calls it? | `Client._send_handling_auth`: one caller, `Client.send`, line 914 | `locate_core`: 17 production call sites in 17 functions (16 in `src/`, 1 in `tools/`), plus 8 in tests |
| Q3 | Which first-party modules does this module import? | `httpx/_client.py`: 12 modules | `src/archkeel/explorer/mcp/server.py`: 16 modules, 2 of them function-local |
| Q4 | Did the index cover this directory, and what is missing? | `httpx/_transports` | `src/archkeel/explorer/mcp` |
| Q5 | Does the contract allow this dependency? | No contract: not applicable | `shell-mcp` uses `shell-exchange` (`process.locate_core`) |

Truth comes from `grep` and Python's `ast` module on the pinned commits.

### Tool calls

| ID | ArchKeel | CBM | Serena |
| --- | --- | --- | --- |
| Q1 | `code_search(text)` | `search_graph(qn_pattern or name_pattern)` | `find_symbol(name_path_pattern)` |
| Q2 | `call_paths(symbol, snapshot, direction="in", depth=1)` | `trace_path(function_name=<qualified name>, direction="inbound", depth=1)` | `find_referencing_symbols(name_path, relative_path)` |
| Q3 | `query_graph("MATCH (a:Module)-[r:IMPORTS]->(b) WHERE a.qualified_name = … RETURN DISTINCT b.qualified_name")` | `query_graph("MATCH (a)-[r:IMPORTS]->(b) WHERE a.file_path = … RETURN DISTINCT …")` | `search_for_pattern("^\s*from \.")` |
| Q4 | `check_index_coverage(scopes=[…])` | `check_index_coverage(scopes=[…])` | `list_dir` (no coverage tool) |
| Q5 | `relationship_review(consumer, provider, compact=true)` | No tool | No tool |

CBM answered `trace_path("_send_handling_auth")` with "ambiguous" and two candidates. The timed run uses the qualified name.

## Answers

| ID | ArchKeel | CBM | Serena |
| --- | --- | --- | --- |
| HTTPX Q1 | Both methods, path and lines | Both methods, path and lines | `Client/send`, path and 0-based lines |
| HTTPX Q2 | `Client.send`, line 914, `source_candidate`, receiver binding | `Client.send`, no call-site line | `Client.send`, line 913 (0-based) |
| HTTPX Q3 | 12 of 12 modules | 41 imported symbols from the 12 modules | 12 import lines as text |
| HTTPX Q4 | 6 files with status `partial`, each with a reason: 5 `star_import` gaps in `__init__.py`, `escaped_write` gaps in 4 files, unlinked calls in `base.py` | `no_recorded_issue`, "best-effort signal only" | File list only |
| Self Q1 | Correct | Correct | Correct, after the language fix |
| Self Q2 | 10 of 17 linked. The 7 others are not listed, and the answer carries `unlinked_calls` and `partial_or_unknown_call_coverage`. 6 of the 7 sit behind function-local imports. | 17 caller names without site lines. One is `contract.py.__file__` instead of `contract_handlers.contract_edit`. Tests are excluded by default. | 17 of 17, plus 8 test sites |
| Self Q3 | 16 of 16 | 14 of 16: the two function-local imports are missing | 17 import lines as text, all 16 modules |
| Self Q4 | 7 entries: 6 `partial` with a reason (`unlinked_calls`, `part_coverage_incomplete`, `collection_gap`) and counts, 1 `excluded` (`not_selected`) | `no_recorded_issue` | File list only |
| Self Q5 | Grant `shell-mcp` → `shell-exchange` with 10 operations, 47 observed sites, 0 findings, 1 undecided condition, 4 coverage gaps | Not available | Not available |

## Latency

Each run opens one stdio session and calls each question 15 times. "Median" is the median of calls 2–15.
"p95" is the 95th percentile of all 15 calls. Three runs for each cell, two for Serena on the
ArchKeel repository. The table shows the median of the run medians and the largest p95.

### HTTPX

| ID | ArchKeel median / p95 ms | CBM median / p95 ms | Serena median / p95 ms |
| --- | ---: | ---: | ---: |
| Q1 | 39 / 45 | 14 / 15 | 108 / 110 |
| Q2 | 37 / 42 | 13 / 14 | 114 / 122 |
| Q3 | 36 / 43 | 14 / 15 | 116 / 121 |
| Q4 | 35 / 38 | 14 / 14 | 104 / 106 |

### ArchKeel repository

| ID | ArchKeel median / p95 ms | CBM median / p95 ms | Serena median / p95 ms |
| --- | ---: | ---: | ---: |
| Q1 | 289 / 372 | 13 / 16 | 107 / 111 |
| Q2 | 244 / 323 | 12 / 16 | 244 / 263 |
| Q3 | 238 / 314 | 48 / 54 | 118 / 122 |
| Q4 | 268 / 342 | 14 / 14 | 105 / 106 |
| Q5 | 602 / 711 | — | — |

Serena answers `list_dir` in about 104 ms. That value looks like a fixed overhead for each call (estimate, not profiled).

### Index and first answer

| Step | ArchKeel | CBM | Serena |
| --- | --- | --- | --- |
| HTTPX, first answer | 578–678 ms (the first `code_search` scans on demand) | 0.61 s for the first index, 0.24–0.55 s for a repeat index | 0.30 s for `find_symbol`, 2.1 s for the first reference query |
| ArchKeel repository, ready | 15.2–17.0 s until `scan_state=ready`, then 12.1–15.5 s for the first `code_search` | 4.46 s for the first index, 0.39–0.45 s for a repeat index | 0.45–0.79 s for `find_symbol`, 2.45–2.48 s for the first reference query |

CBM keeps its index in `~/.cache/codebase-memory-mcp` between sessions. ArchKeel builds its snapshot in each
new session. Serena keeps a cache in `.serena/` in the project.

[Issue #2652](https://github.com/rapiddweller/archkeel/issues/2652) measured older builds with other
questions: ArchKeel 50–1,742 ms and CBM 14–178 ms. Those numbers do not compare directly with this table.

## Four-language baseline

The second measurement uses ArchKeel `fd9a648686c5ef9a1f16caca627ee8c57fbb56dd`
with release core SHA-256 `c2cb3ed560ad6837c5fb08a4f4f603278e1d6bf4b0285d0fcaf4d099ed68b5cd`.
It uses the same machine, client, competitors, questions and two Python inputs as above.
The one-minute load ranged from 74 to 157 across sessions. Compare changes in paired runs.
Do not use the difference from the earlier table as a regression estimate.

| Additional input | Q1 and Q2 symbol | Q3 source | Q4 scope |
| --- | --- | --- | --- |
| [sharkdp/fd](https://github.com/sharkdp/fd/tree/d5e53849ce96ee1dd8a9a8daa50942bc820d7811) | `construct_config`, `src/main.rs:252` | `src/output.rs` | `src/filter` |
| [immerjs/immer](https://github.com/immerjs/immer/tree/f7ed8c8f61d4bff2b91ad4876dcd36b4514ed8bc) | `isDraftable`, `src/utils/common.ts:46` | `src/utils/common.ts` | `src/utils` |
| [dart-lang/args](https://github.com/dart-lang/args/tree/7a2dfb528768f0a2e5680f711dbfb948f1d6c255) | `_isLetterOrDigit`, `lib/src/parser.dart:368` | `lib/src/parser.dart` | `lib/src` |

Use `--code` for the additional inputs. Keep Self in `--system` mode.
Leave `ARCHKEEL_ALLOW_BUILD` unset. The fd result measures navigation without a Cargo build.
Use a separate clone for Serena and select the language of the question.
The first TypeScript input, `sindresorhus/ky`, failed twice with `TS6053` for `@sindresorhus/tsconfig`,
including after installation. The measurements use Immer instead.

### Recall and coverage

Count production calls by file and line. Check Python with `ast`. For the other inputs,
inspect each occurrence of the call in tracked `src` or `lib` files. Exclude declarations and tests.
Count distinct first-party modules from the written imports. Check Q4 paths with `git ls-files`.
Time the first page. Follow Q1–Q4 cursors outside the timing and check the returned totals.
Exclude the Q2 seed. An unavailable query contributes no sites to recall.

| Input | ArchKeel Q2 sites | CBM Q2 names | Serena Q2 sites | ArchKeel / CBM Q3 modules | ArchKeel Q4 paths |
| --- | ---: | ---: | ---: | --- | --- |
| HTTPX | 1/1 | 1 | 1/1 | 12/12 · 12/12 | 6/6 partial |
| Self | 10/17 | 17 | 17/17 | 16/16 · 14/16 | 6 partial, 1 excluded |
| fd | 0/1 | 1 | 1/1 | 5/5 · 5/5 | 4/4 partial |
| Immer | 13/14 | 13 | 14/14 | 1/1 · 1/1 | 4/4 partial |
| args | 0/3 | 3 | 3/3 | 4/4 · 4/4 | 10/10 unknown |

CBM gives no call-site lines. Immer has two calls in `walkValue`. The 13 names cannot prove 14 sites.
One Self name is wrong, as in the original run. Group CBM symbols by their source module for Q3.
Serena's text search exposed the imports. It did not resolve module identities.
CBM reported `no_recorded_issue` for each scope. Serena listed the paths. Neither result proves coverage.

ArchKeel kept `src/main.rs:112` in fd unresolved: `no unique compiler call evidence`.
It missed the call in the `get` method of `objectTraps` at `src/core/proxy.ts:143` in Immer.
The Immer response also contained a test site. Dart reported `source_calls: unsupported`.
It returned no definition ID, so Q2 could not run.
Six missing Self sites use local imports. `tools/self_check_gate.py:269` is outside the configured Python root.
Keep that site in the denominator. Self Q5 returned 5 of 47 sites on the first page.
The full counts were 46 covered, one undecided, no findings and four gaps.

### First Q1 response in seconds

Each cell gives the median of three sessions: **after initialization / from process launch**.
Include the full index for CBM and the wait for `ready` on Self.
Use a fresh clone path for each cold CBM and Serena session. ArchKeel builds a new snapshot each session.
The operating system and toolchain caches can be warm.

| Input | ArchKeel | CBM | Serena |
| --- | ---: | ---: | ---: |
| HTTPX | 1.48 / 2.83 | 1.34 / 2.20 | 0.67 / 3.27 |
| Self | 113.11 / 114.05 | 16.08 / 17.35 | 1.60 / 4.85 |
| fd | 0.81 / 2.08 | 1.83 / 3.76 | 1.11 / 3.38 |
| Immer | 2.46 / 3.62 | 1.48 / 3.29 | 0.91 / 3.92 |
| args | 0.49 / 1.84 (miss) | 1.54 / 3.23 | 1.43 / 3.42 |

### Warm calls in milliseconds

Three sessions per row. Each cell gives **median / p95** with the original harness formula.
The harness uses rank 14 of all 15 calls for p95. This small sample does not describe rare delays.

| Input | Server | Q1 | Q2 | Q3 | Q4 | Q5 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| HTTPX | ArchKeel | 54/62 | 49/55 | 54/64 | 51/62 | — |
| | CBM | 14/16 | 14/15 | 16/21 | 14/16 | — |
| | Serena | 105/108 | 120/129 | 119/122 | 104/106 | — |
| Self | ArchKeel | 1210/2904 | 832/2069 | 819/1376 | 960/1484 | 2501/3423 |
| | CBM | 15/16 | 14/16 | 57/63 | 14/15 | — |
| | Serena | 105/109 | 400/928 | 118/127 | 104/106 | — |
| fd | ArchKeel | 52/147 | 52/97 | 56/83 | 54/66 | — |
| | CBM | 14/17 | 14/16 | 14/16 | 14/15 | — |
| | Serena | 105/108 | 110/178 | 118/127 | 104/107 | — |
| Immer | ArchKeel | 105/159 | 81/103 | 82/235 | 74/125 | — |
| | CBM | 15/15 | 14/17 | 15/17 | 14/14 | — |
| | Serena | 105/116 | 131/204 | 119/123 | 105/106 | — |
| args | ArchKeel | 52/87 (miss) | — | 59/122 | 50/70 | — |
| | CBM | 14/15 | 14/47 | 14/15 | 14/14 | — |
| | Serena | 104/107 | 121/213 | 120/136 | 105/110 | — |

### Where Self spends time

In a separate instrumented run, verification took 57.7 s to become ready. The first code search took another 36.4 s.
The two Core runs took 14.0 s and 8.1 s. The shell spent 13.0 s and 13.7 s storing relations.
The warm profile traced most Q1–Q4 time to Git status and file checks. Q5 also read the stored revision and the live contract.
These are phase measurements, not additional latency samples.

## What this does not show

- One machine, shared with other work. The load can move the numbers by tens of percent (estimate).
- The five inputs have one selected caller question each. They do not establish language-wide recall.
- Answer completeness has five questions. It is a spot check, not a recall study.
- Token cost of the answers was not measured. ArchKeel answers are larger because they carry coverage and gaps.
- Serena can also edit code. This comparison covers only what an agent can find out.

## Reproduce

1. Clone HTTPX and check out `e347fb5e93b91f7cf63a575f595f33db8d90fe20`.
2. Clone ArchKeel and check out `f932d290dd14d12897e51c06d2c8a276e065a9df`.
3. Use a separate checkout for the server. For the four-language baseline, check out `fd9a648686c5ef9a1f16caca627ee8c57fbb56dd` there.
4. Build the server with `make core` and `uv sync --locked --extra mcp`.
5. Install CBM 0.12.1 from its [releases](https://github.com/DeusData/codebase-memory-mcp/releases).
6. Clone the additional inputs at the linked commits for the four-language baseline.
7. Run three sessions per input with the server commands and tool calls on this page.

The original harness below times the first page. For the four-language run:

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
