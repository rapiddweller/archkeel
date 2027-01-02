---
name: archkeel
description: Use when defining or reviewing the architecture of a repository, or when checking an Archkeel repository before submitting code ("does this change break the architecture?", "check the contract").
---

# Archkeel

Archkeel is a deterministic architecture checker. A native collector observes the code, the Rust
core evaluates a declared contract of components and rules against that observation, and the
current verdict is `PASS`, `CONDITIONAL_PASS`, `FAIL` or `UNKNOWN`. Report the approved premise
behind a conditional pass. A refusal gives no verdict. Never count UNKNOWN as compliance.

Ordinary Explore needs no optional Rust compiler facts. Only request them on explicit instruction
via MCP `collect_compiler_facts()`, the [REST endpoint or a single CLI invocation](https://github.com/rapiddweller/archkeel/blob/main/docs/reference.md#request-rust-compiler-facts).
Never enable builds for the whole session.

A window is runtime behavior the scan cannot bound. Close an eligible window with an approved
contract entry, or change the code to turn it into a door. Never hide a window to report PASS.
See [doors and windows](https://github.com/rapiddweller/archkeel/blob/main/README.md#doors-and-windows)
for examples and the current approval limits.

## Install

Install the prebuilt wheel, which carries the core binary and the MCP server:

```sh
uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel>=5.0.0.dev0'
archkeel --version
```

Without uv, use `python -m pip install --only-binary=archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel>=5.0.0.dev0'`.

Install only with this command. Never run cargo, make, maturin, uv sync, uv run or pip install
from a checkout or the plugin directory to get the CLI. If the install fails, report the platform
and the error, and stop.

## MCP-first agent workflow

**MCP (`archkeel mcp`) is the default interactive architecture workflow for coding agents.**
Use MCP tools to inspect structure, verify verdicts, read contract state, and author draft intent:

- Session & discovery: `session_info`, `overview`, `map`, `children`, `search`, `relations`,
  `evidence`, `source`, `story`, `stories`, `story_read`, `story_template`, `story_save`
- Verification & rules: `verdict`, `verify`, `findings`, `unknowns`, `windows`, `rules`,
  `proposals`, `verification`, `rescan`, `rule_catalog`
- Contract authoring (Core Writer): `contract_revision`, `contract_read`, `contract_edit`

For live verification and Discovery, call `session_info()` before querying.
While `scan_state` is `pending`, retry `session_info()` with a delay and a deadline.
On `failed`, report `message`, correct the cause and restart. Until `ready`,
only `session_info()` can run. `--code` scans on demand and has no `scan_state`.

Use the CLI (`archkeel`) for **installation, initial bootstrap (`archkeel init`), standalone
human runs, shell scripting, and CI** (`archkeel validate --summary`, `archkeel report --output ...`).

**Do not silently fall back to CLI contract commands, ad-hoc JSON scripts, or direct
`.archkeel.json` edits when MCP is available or misconfigured.** If MCP tools are unavailable or
fail, report the concrete cause and exact recovery step from the diagnostic taxonomy:

- `missing_registration`: Installing a skill (`archkeel skill install codex` or
  `archkeel skill install claude`) writes `SKILL.md` and creates missing
  `.archkeel/templates/story.md` and `.archkeel/templates/example.story.json` files without
  replacing existing ones. It does **not** register or connect the MCP server. Register the
  command `archkeel mcp` first:
  `codex mcp add archkeel -- /abs/path/to/archkeel mcp --root /abs/path/to/repo`, then start a
  new client session.
- `configured_server_not_loaded`: `archkeel` appears in client config (e.g. `codex mcp list`),
  but the currently running agent session was started before registration or without reloading
  MCP servers. Start a fresh client session or reload MCP servers.
- `connection_failure`: Client failed to start `archkeel mcp` (missing `archkeel-core` or invalid
  `--config`). Run `archkeel mcp --root /abs/path/to/repo`
  directly in a shell to read its stderr error. If it names a missing Python package, the
  installation is not complete: run the install command above again.
- `wrong_worktree`: `session_info(expected_root="<cwd>")` shows `bound_worktree` points to a
  different repository or Git worktree. Re-register `--root` for the active worktree and reload.
- `unsupported_capability`: Requested operation is unavailable in the active `session_mode`.
  In `target` mode (`--target`), `rescan()` refreshes the target contract projection only — it is
  NOT a source scan (`verdict`/`findings` return `not_available`). In `pinned_snapshot` mode
  (`--snapshot`), `rescan()` is refused (`cause: "pinned_snapshot"`). Start with `--root` (and
  `--system` for multi-part trees) for live verification.
- `rejected_input`: `contract_edit` returned `outcome: "refused"` (`stale`, `invalid`, `unsafe`,
  `store`, `exists`) or `could_not_run` / `failed_after_write` / `unknown_outcome`. On `stale`
  or `read_revision_before_retry: true`, call `contract_revision()` before retrying; check
  `session_info()['contract_edit_schema']` for valid operations.

## Trace a code change

Start with `--code` for on-demand analysis without a verification snapshot.
Check the expected root and `capabilities.code_analysis` in `session_info`.
Use `code_search(answer="complete")` to get a definition ID and snapshot. Pass both to
`call_paths` and inspect the cited lines with `code_source`. For checked callers or a
snapshot from a call search, use `code_search(scope="calls", answer="complete")`.
The early answer is written calls, target not checked. It has no snapshot.
Use `change_impact` for a Git comparison. Use `tests_only=true` to see test paths
and the distinct test count per side. Check both sides, the test markers,
the limits and unresolved calls. Follow `next_cursor` before a new analysis.
A static path cannot prove that a test ran. These queries refresh Discovery
independently of the architecture verdict. Use `rescan` for a new verdict.

Over Studio HTTP (`archkeel studio . --no-open`, with `URL` set to the printed base URL without
a trailing `/`), you can inspect calls directly:

```sh
curl -G "$URL/api/v1/search" --data-urlencode "text=FUNCTION"
curl -G "$URL/api/v1/relations" --data-urlencode "element=ID" -d direction=out -d kind=call --data-urlencode "snapshot=SNAPSHOT"
```

Follow `next_cursor` with `--data-urlencode "cursor=CURSOR"` and `--data-urlencode "snapshot=SNAPSHOT"` until it is null. These routes do
not find a complete path, and a candidate is not a resolved call. Missing or unresolved calls do
not prove no runtime call.

## 10-step MCP authoring & verification workflow

1. Bootstrap with `archkeel init` if the repository lacks `.archkeel.json` and `archkeel.toml`.
2. Connect `archkeel mcp --root <repo>` (or `--target` for contract-only authoring, `--system` for
   multi-part trees) and call `session_info()` to verify `bound_worktree`, `session_mode`, and
   `fresh_measurement_supported`.
3. Call `contract_read()` and `contract_revision()` to read the current marker-6 tree and revision.
4. Apply one typed change via `contract_edit(expected_revision=rev, edit=...)`. Edits write
   **DRAFT intent** (`authorized: false`) and never auto-approve observed dependencies.
5. Read back the returned `revision` and confirm the updated document with `contract_read()`.
6. Verify optimistic concurrency: retrying an edit against the previous `rev` returns
   `outcome: "refused"`, `cause: "stale"` along with the newer `revision`.
7. Confirm the newer contract document remained unchanged via `contract_read()`.
8. Refresh the active MCP snapshot projection by calling `rescan()`.
9. Respect session mode boundaries: in `target` mode, `rescan()` updates only the declared target
   projection (no source scan runs); in `live_part` / `live_system` mode, `rescan()` runs source
   collection and Core verification.
10. Read the updated `verdict()`, `findings()`, `unknowns()`, and `rules()` via MCP (or run
    `archkeel validate --json` in CLI/CI when switching from Target-mode authoring to source
    verification).

## CLI reference (bootstrap, standalone, and CI)

The Rust core decides `validate` and `report`. There is no Python fallback. Install the prebuilt wheel as above.
Only a maintainer of ArchKeel itself builds the core with `make core` in a source checkout.

- `archkeel validate [--root PATH] [--config PATH] [--system] [--json | --text | --summary]`
  checks the contract. PASS and CONDITIONAL PASS exit 0, FAIL exits 1, UNKNOWN exits 3, and a refusal exits 2.
  Pass `--system` to verify all parts of a multi-part contract tree together.
  Read `WINDOWS-ACCEPTED` for each frame. An unapproved window fails this rule and the run.
  Keep every measured window in the inventory. Missing evidence holds only the results that read it.
- `archkeel report [--system]` prints the same frame with the same exit codes. Add `--topology`
  for the bounded topology. `--output PATH` writes JSON by default (`--format json`) or Markdown
  (`--format markdown`): `archkeel report --output report.json` or
  `archkeel report --output report.md --format markdown`. Without `--output`, `--format` is
  refused.
- `archkeel studio [PATH | --root PATH] [--restart]` opens ArchKeel Studio (`explore` is an alias).
  This is the one standard command: Explore, Design, Scenarios and Atlas are in one tab on one port.
  Never start two Studio instances, for example one for Explore and one for Design. A second run for
  the same repository, mode and configuration reuses the running Studio and prints its URL.
  `--restart` asks that Studio to stop with its private token, then starts a new one; it fails if
  the old Studio stays live. `--port` always starts a new server and cannot combine with `--restart`.
  Use `--discovery` (observed source, no contract), `--target` (declared contract only) or
  `--system` (all parts) to select the scope explicitly.
- `archkeel contract revision [--root PATH]` and
  `archkeel contract edit --expected-revision REV (--edit JSON | --edit-file FILE)` expose the same
  Core Writer as MCP `contract_revision` and `contract_edit` for non-MCP scripts.
  Run `archkeel contract edit --help` for the full list of `op` values (`init_contract`,
  `add_component`, responsibility/interface/operation/type/grant/rule ops, `set_layer`,
  `set_lifecycle`, `set_layout`). `ItemBinding` uses `module.path:Symbol`.
  In a grant's `through` list, use `interface.operation` for one operation or `interface` for
  all active operations with explicit bindings, including future additions. A whole-interface
  selector also grants the members listed in the interface's `uses`. A provider interface with no
  operations must list at least one member. `through: []` selects no operation or interface.
- `archkeel rules --json` lists rule forms and language support (same catalog as MCP `rule_catalog`).
- `archkeel skill install claude` or `archkeel skill install codex` writes this skill file and
  creates `.archkeel/templates/story.md` and `.archkeel/templates/example.story.json` without
  replacing existing files (AD-1115).
- `archkeel init` (or `archkeel init --out <FOLDER>`) drafts `archkeel.toml` and the marker-6
  contract skeleton. It reads the manifests of a Cargo workspace or Python project. For TypeScript,
  Dart, Java, Kotlin and one Rust crate it runs a Discovery scan and proposes the measured folders.
  In an open MCP session, `contract_draft` gives the draft. `init` never replaces existing files or runs verification. See `docs/onboarding.md`.

Unknown commands (such as `check`, `guide`, `story`, `view`, and `trace`; use Studio or MCP for
stories per AD-1019) and removed 4.0.1 options (such as `--baseline`, `--write-baseline`,
`--component`, and `--write-graph`) exit 2 with `invalid_input`. Never report PASS after a refusal.

## Which projects get a verdict

Check the [rule catalog](https://github.com/rapiddweller/archkeel/blob/main/docs/rules.md)
for the selected profile. A profile can refuse a rule or lack evidence to decide an admitted rule.
Do not report PASS for a supported subset of a project. Per-language limits are in
[known limits](https://github.com/rapiddweller/archkeel/blob/main/docs/known-limits.md).

## Configuration and contract

`archkeel.toml` names one scan. See the [configuration reference](https://github.com/rapiddweller/archkeel/blob/main/docs/reference.md#configuration)
for `roots`, `namespace`, and supported `language` values.
The contract tree uses directory-owned `.archkeel.json` nodes discovered from the repository root;
the `contract` key in `archkeel.toml` was removed in 5.0.

The architect owns the target. Never write a rationale or choose an allowed dependency yourself:
ask, and write the architect's own words with `decided_by: "architect"`. Mark what you decided
without them `decided_by: "agent"`. Never treat an observed import as permission.

## Daily loop

1. Verify over MCP (`rescan()` -> `verdict()`, `findings()`, `unknowns()`) or run
   `archkeel validate --json` before submitting a change. Read `status` and `frame.rules`, not only
   the exit code.
2. On FAIL, fix the code so the rule passes. Never weaken or delete a rule to make a violation
   disappear unless the component owner approves the contract change.
3. On UNKNOWN, read the gaps and the rules they hold. Name them to the owner. Do not present UNKNOWN
   as PASS or hide a window.
4. For a visual browser view, run `archkeel studio .` (or `archkeel report --output report.md --format markdown`).

## Exit codes

The [reference](https://github.com/rapiddweller/archkeel/blob/main/docs/reference.md) has the
per-command exit table. `--json` prints JSON also in a terminal; `--text` prints text also without one.
