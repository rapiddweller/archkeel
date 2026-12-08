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

- `archkeel validate [--root PATH] [--config PATH] [--json | --text]` checks the contract.
  PASS exits 0, FAIL exits 1, UNKNOWN and a refusal exit 2.
  A rule about written structure can pass while the inventory contains an unapproved window. Read
  `WINDOWS-ACCEPTED` for each frame. An unapproved window fails this rule and the run.
  Keep every measured window in the inventory. Missing evidence holds only the results that read it.
  An approved `declarations.window_patterns` entry covers only its exact sites and current facts.
  Use the pattern count and site IDs in the frame to review what it accepts.
- `archkeel report` prints the same frame with the same exit codes. Add `--topology` for the bounded
  topology. `--output PATH` writes one static HTML page; `--output PATH --format json` writes the
  frame instead: `archkeel report --output report.json --format json`. Without `--output`, the
  format option is refused. No file is written by default. The parent of `PATH` must exist.
- `archkeel studio [PATH | --root PATH]` opens the local Explorer. Existing scripts can use
  `archkeel explore`. With an existing scan configuration, use `--discovery` to inspect
  observations without a Contract or a verdict. Use `--config PATH` to select the configuration.
- `archkeel rules --json` lists rule forms and language support without a project.
  The Explorer MCP tool `rule_catalog` returns the same catalog.
- `archkeel skill install claude` or `archkeel skill install codex` writes this skill file.
- Run `archkeel init` to draft configuration and Contract files from the folder layout.
  `init` does not replace existing files or run Verification. Ask the owner about each `TODO`.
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
A component may name a contract of its own with `inside`; the core reads each mount.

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
4. For a picture, run `archkeel report --topology --output report.html` and open the page.

## Exit codes

The [reference](https://github.com/rapiddweller/archkeel/blob/main/docs/reference.md) has the
per-command exit table. `--json` prints JSON also in a terminal; `--text` prints text also without one.
