---
name: archkeel
description: Use when defining or reviewing the architecture of a repository, or when checking an Archkeel repository before submitting code ("does this change break the architecture?", "check the contract").
---

# Archkeel

Archkeel is a deterministic architecture checker. A native collector observes the code, the Rust
core evaluates a declared contract of components and rules against that observation, and the
verdict is PASS, FAIL or UNKNOWN. UNKNOWN is not PASS. Nothing is enforced by convention alone.
PASS under assumption depends on a named premise; report that premise with the verdict.

A window is runtime behavior the scan cannot bound. Close an eligible window with an approved
contract entry, or change the code to turn it into a door. Never hide a window to report PASS.
See [doors and windows](https://github.com/rapiddweller/archkeel/blob/main/README.md#doors-and-windows)
for examples and the current approval limits.

## What this line serves

The Rust core decides `validate` and `report`. There is no Python fallback. In a source checkout,
run `make core` to build the core binary first.

- `archkeel validate [--root PATH] [--config PATH] [--system] [--json | --text | --summary]`
  checks the contract. PASS exits 0, FAIL exits 1, UNKNOWN and a refusal exit 2.
  Pass `--system` to verify all parts of a multi-part contract tree together.
  A rule about written structure can pass while the inventory contains an unapproved window. Read
  `WINDOWS-ACCEPTED` for each frame. An unapproved window fails this rule and the run.
  Keep every measured window in the inventory. Missing evidence holds only the results that read it.
  An approved `declarations.window_patterns` entry covers only its exact sites and current facts.
  Use the pattern count and site IDs in the frame to review what it accepts.
- `archkeel report [--system]` prints the same frame with the same exit codes. Add `--topology`
  for the bounded topology. `--output PATH` writes JSON by default (`--format json`) or Markdown
  (`--format markdown`): `archkeel report --output report.json` or
  `archkeel report --output report.md --format markdown`. Without `--output`, `--format` is
  refused. No file is written by default. The parent of `PATH` must exist.
- `archkeel studio [PATH | --root PATH] [--config PATH] [--system | --discovery | --target]`
  opens ArchKeel Studio. Existing scripts can use `archkeel explore`. Use `--target` to inspect and
  author the declared contract tree without collecting source, `--discovery` (with an existing scan
  configuration) to inspect observations without a Contract or verdict, or `--system` to verify all
  parts together.
- `archkeel contract revision [--root PATH]` reads the contract revision that the next edit must
  carry. `archkeel contract edit --expected-revision REV (--edit JSON | --edit-file FILE)` sends
  one typed edit to the Core's Contract Writer. Edits write draft intent and authorize nothing.
  The MCP server exposes the same tools as `contract_revision` and `contract_edit`.
  Run `archkeel contract edit --help` for the full schema. Supported `op` values (unknown fields are
  refused):
  - `init_contract` (`id`, `responsibilities`, use `--expected-revision none`),
    `add_component` (`directory`, `id`, `responsibilities`)
  - `add_responsibility` / `remove_responsibility` / `add_forbidden_responsibility` /
    `remove_forbidden_responsibility` (`component`, `text`)
  - `add_interface` (`component`, `id`, `operation`), `remove_interface` (`component`, `id`)
  - `add_operation` / `set_operation` (`component`, `interface`, `operation`),
    `remove_operation` (`component`, `interface`, `name`)
  - `add_type` (`component`, `data_type`), `remove_type` (`component`, `name`)
  - `add_grant` / `set_grant` (`component`, `grant`: `{component, rationale, through, ...}`),
    `remove_grant` (`component`, `provider`)
  - `set_layer` (`component`, `layer`), `set_lifecycle` (`component`, `lifecycle`: `"planned"` or
    `null`), `set_layout` (`positions`: `[{id, x, y}]`)
  - Identifier formats: `ItemBinding` (`binding`) uses `module.path:Symbol` (never a bare module);
    `OperationRef` (`grant.through[]`) uses `interface.operation` (`[]` for no operations).
- `archkeel rules --json` lists rule forms and language support without a project.
  The Explorer MCP tool `rule_catalog` returns the same catalog.
- `archkeel skill install claude` or `archkeel skill install codex` writes this skill file.
- Run `archkeel init` (or `archkeel init --out <FOLDER>`) to draft `archkeel.toml` and the
  directory-owned Contract skeleton for Cargo workspaces and Python projects through the Core's
  writer (TypeScript, Dart, and single-crate Rust are refused). `init` does not replace existing
  files or run Verification. Ask the owner about each `TODO`. After `archkeel studio`, run
  `archkeel init --from-snapshot <SNAPSHOT> --out <FOLDER>` to write `.archkeel.draft.json`
  proposals (never read by the Core as authorization).
  `validate` and `report` refuse missing configuration or a required Contract without a verdict.
  They do not draft files. See `docs/onboarding.md`.

Release 4.0.1 has `check`. Saved reports, `architecture.json`, amendments, `--component` and
`--write-graph` are refused by option name. A refusal is not a result: never report PASS after one,
and never run a refused command in a loop. Tell the owner and use release 4.0.1 when they need it.

## Find a story path

Run `archkeel studio PATH --no-open` and keep it running. Set `URL` to its URL without the final `/`.
Search with `curl -G "$URL/api/v1/search" --data-urlencode "text=FUNCTION"`.
Follow each returned element ID with
`curl -G "$URL/api/v1/relations" --data-urlencode "element=ID" -d direction=out -d kind=call`.
Follow `next_cursor` pages. A candidate or missing call is not a proven path.
See the [story format and query guide](https://github.com/rapiddweller/archkeel/blob/main/docs/explorer.md#write-a-story).

## Which projects get a verdict

ArchKeel collects source evidence for Rust, TypeScript, Python and Dart.
Rule coverage depends on the language and the available evidence.
Python and Dart support import and interface boundary checks.
Python also checks direct function calls for `call_owner`.
Dart checks cycles when the package map is complete.
Unsupported or unproved cases remain UNKNOWN.
Python and Dart can check named imports against a declared `interface_boundary`.

Do not report PASS for a supported subset of a project. Per-language limits are in
[known limits](https://github.com/rapiddweller/archkeel/blob/main/docs/known-limits.md).

## Configuration and contract

`archkeel.toml` names one scan. The [schema](https://github.com/rapiddweller/archkeel/blob/main/schema/archkeel.schema.json)
defines it:

```toml
[scan]
roots = ["src"]
namespace = "app"
language = "typescript"
```

The contract tree is found from the repository root (`.archkeel.json`); the key `contract` was removed in 5.0.

`language` is `rust`, `typescript`, `python` or `dart`; a missing value selects `python`. The
contract lists components, `requires` entries and rules. Rule kinds and selectors are in the
[rule catalog](https://github.com/rapiddweller/archkeel/blob/main/docs/rules.md) and the
[reference](https://github.com/rapiddweller/archkeel/blob/main/docs/reference.md).
The contract tree uses directory-owned `.archkeel.json` nodes under the repository root. Each
component directory holds its own `.archkeel.json` node; the Core discovers the whole tree from the
root `.archkeel.json`.

The architect owns the target. Never write a rationale or choose an allowed dependency yourself:
ask, and write the architect's own words with `decided_by: "architect"`. Mark what you decided
without them `decided_by: "agent"`. Never treat an observed import as permission.

## Daily loop

1. Run `archkeel validate --json` before you submit a change. Read `status` and `frame.rules`
   (each rule id with its state), not only the exit code.
2. On FAIL, fix the code so the rule passes. Never weaken or delete a rule to make a violation
   disappear, unless the owner of the component approves the change of the contract.
3. On UNKNOWN, read the gaps and the rules they hold. Name them to the owner.
   Do not present UNKNOWN as PASS or hide a window.
4. For an interactive view, run `archkeel studio .` (or `archkeel report --output report.md --format markdown` for a Markdown guide).

## Exit codes

The [reference](https://github.com/rapiddweller/archkeel/blob/main/docs/reference.md) has the
per-command exit table. `--json` prints JSON also in a terminal; `--text` prints text also without one.
