# The Python shell

The Python shell in `src/archkeel` starts the core binary. Commands can read a frame.
For live Explorer sessions, [store selection](../../src/archkeel/explorer/publish/current_store.py)
asks Core to check inputs and build missing or stale layers. Rust publishes the SQLite
files. Python [pins and reads them](../../src/archkeel/explorer/snapshot/store.py).
See [what survives a restart](../evidence/architecture-baseline.md#storage-paths).
The core calls eval, the only authority for architecture verdicts
([AD-432](decisions/ad-432-the-rust-core-is-the-only-decision-path.md),
[AD-2610](decisions/ad-2610-eval-owns-rule-verdicts.md)).
Archkeel checks the shell with its own core and the contract tree in
`.archkeel.json` and `src/archkeel/.archkeel.json` (AD-478). Run `make self-check` to check it.
The target checks the shell, core and Studio in one system run.
See the [current verdict policy](../evidence/architecture-baseline.md#current-verdict-policy).

## 1. Package boundaries

The `python-shell` node groups the packages. Each package below has its own contract.
The component ID is `shell-` plus the package name, except for `explorer/http`.
That component keeps the ID `shell`. Studio uses its HTTP routes. Only Python callers
select the operations that start and manage the server.

| Package under `src/archkeel` | Responsibility |
|---|---|
| `cli` | Run commands, draft project files, start Studio and deliver text, JSON and the exit code. |
| `exchange` | Bind typed scan requests, run Core and check its replies. |
| `git` | Read repository identity, file lists and objects. Prepare disposable scan copies. |
| `delivery` | Share the exit table, verdict views, text labels and atomic file operations across clients. |
| `explorer/snapshot` | Pin and read immutable SQLite files and keep the rescan history. |
| `explorer/records` | Read records, match definitions, validate filters and bound pages. |
| `explorer/verification` | Read findings, verdicts, windows and freshness. Preserve the historical verdict. |
| `explorer/source` | Read source sites and call paths. Compare source trees and dependencies. |
| `explorer/map` | Project elements and relations into a scoped map. |
| `explorer/review` | Compare selected declarations with observed sites and present engineering views. |
| `explorer/query` | Dispatch indexed reads and keep the caches of one generation. |
| `explorer/publish` | Select a current store or request publication from Core for a live scan or target. |
| `explorer/stories` | Request drafts from the model. Read, check and save stories against snapshot evidence. |
| `explorer/draft` | Plan a first contract from the measured folders. Write a confirmed plan through the Contract Writer. |
| `explorer/code` | Run live code and impact queries using the selected snapshot layers. |
| `explorer/http` | Serve local Studio routes and manage the server instance. |
| `explorer/mcp` | Register tools and serve MCP sessions over standard input and output. |

`archkeel` and `python -m archkeel.cli` start the CLI. `archkeel mcp` reads the options there and
calls `explorer.mcp.server.main`. Only this command loads the MCP transport library. For live Explorer sessions, the CLI and
MCP use `explorer.publish.prepare`. MCP does not import the CLI.

```text
cli → explorer.http ─┐
                     ├→ explorer.query.dispatch.query → feature readers → records
      explorer.mcp ──┘
```

The feature readers use the page and filter operations in `records`. They never call back
into the dispatcher. Map and review use one definition check in `records.definitions`.
The dispatcher passes the cached verification projection to the reader. The reader does
not construct the engineering cache or depend on a transport.

`REQUIRES` checks dependencies. `INTERFACE-BOUNDARY` checks the selected imports.
`SHELL-LAYER-ORDER` checks the direction of grants. `CYCLES` and `NATIVE-NO-MODULE-CYCLES`
check component and module cycles. `SHELL-FILE-SIZE` enforces 500 lines per file.
`SHELL-ONLY-LAUNCH-STARTS-A-PROCESS` limits process access to `exchange.native_scan`,
`git.repository` and `explorer.stories.story_model`. The grant to `native-core` describes the process protocol.

## Client boundary

For a live session, follow [CLI startup](../../src/archkeel/cli/core_explorer.py)
and [MCP startup](../../src/archkeel/explorer/mcp/session.py) to the shared
[preparation path](../../src/archkeel/explorer/publish/prepare.py).
Check [Studio](../../src/studio/architecture.md) for the HTTP exchange. A missing
or refused result does not authorize either client to invent a verdict.

The [earlier traces, client decisions and graph](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/shell.md#2-low-level-is-shell-clients-and-gate)
refer to specific revisions. Use the [owner decisions](native.md#owner-decisions)
for D6 and D11. Preserve the same evidence and domain meaning across clients.
