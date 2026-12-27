# Migrate an architecture gate from ArchKeel 4.0.1 to 5.0

This guide is for the architecture gates of EE and CE. It lists the old command or import, the new
command, and the JSON key to read. Each fact is measured on the 5.0 line at commit `7a10dbb27`, or
it is linked to a merged pull request or decision record. Each command in the block
[Commands the guide runs](#commands-the-guide-runs) is run by `tests/test_doc_migration_guide.py`.

## 1. What changes

- The Python engine is gone. The modules `archkeel.analyzer`, `archkeel.check` and `archkeel.ir`
  are not in 5.0 (measured: `importlib.util.find_spec` finds none of them).
- The Rust core decides each run ([AD-432](architecture/decisions/ad-432-the-rust-core-is-the-only-decision-path.md)).
  The command line prints its frame. Read the JSON.
- `check` and `report --input` are removed and exit 2 with `invalid_input` ([#2020](https://github.com/rapiddweller/archkeel/pull/2020)).
- Exit codes: `0` is PASS. `1` is FAIL. `2` is a refusal or a delivery failure. `3` is UNKNOWN.
  UNKNOWN never exits 0.

## 2. Old command or import, new command, JSON key

| Old (4.0.1) | New (5.0) | JSON key to read |
|---|---|---|
| `archkeel report --output architecture.json --json` | `archkeel report --json` (prints the frame) | `status`, `exit_code`, `frame` |
| `archkeel report --input architecture.json --only architecture --full --json` | removed (`invalid_input`, exit 2). Use `archkeel report --json`. | `frame.rules`, `frame.gaps` |
| `archkeel validate --baseline known-violations.json --json` | removed (retired); use the verdicts of the rules | none |
| `archkeel validate --write-baseline known-violations.json` | removed (retired) | none |
| `archkeel report --output architecture.html` | `archkeel studio` (or `archkeel report --output report.md --format markdown`) | none |
| `archkeel --version` | the same command | none |
| EE `script/architecture`: `archkeel.analyzer.python.collect.PythonProviderCollector`, `archkeel.check.report.run_report`, `archkeel.check.validation.run_validate`, `archkeel.render.html.render_architecture_html` | a subprocess: `archkeel validate --json`, then `archkeel report --output FILE` | `status`, `exit_code` |

Use a subprocess for the gate. Do not import a Python module of ArchKeel. Section 1 gives the reason.

### MCP server entry point

Replace `python -m archkeel.explorer_mcp` with `archkeel mcp` in your MCP client.
If the client starts Python directly, use `python -m archkeel.cli mcp`.
The package has no `mcp` extra: `pip install archkeel` includes the server,
except with a Python for Intel on macOS ([known limits](known-limits.md)).
Keep the same arguments, including `--root`. The MCP tool names stay the same.

### Old JSON keys of the CE gate

The CE gate of 4.0.1 read these keys of `validation.json` and `completion.json`
(`tests_ce/architecture/completion_gate.py`). The 5.0 key is listed in the second column.

| 4.0.1 key | 5.0 key | Note |
|---|---|---|
| `exit_code` | `exit_code` | Top level of the document. |
| `diagnostics` (list) | `frame.gaps`, each with `kind`, `reason`, `subject` | Each gap has one kind. |
| `measurements.scalars` | `frame.measures` | Keys of the 5.0 counters: `calls_unresolved`, `typing_positions`, `untyped_private_accesses`. |
| `architecture_projection.contract_digest` | `frame.contract_digest` | The digest of the contract. |
| `recorded_unknowns` | `baseline.accepted_unknowns` (a count), and the file key `unknowns` (a list) | An accepted UNKNOWN is in the file. |
| `report_filter`, `filtered_violations` | none | `--only` is refused. Read `frame.rules` and `frame.violations`. |

The 5.0 keys above are the keys that the test `tests/test_cli_consumer_frame.py` pins
([#2015](https://github.com/rapiddweller/archkeel/pull/2015)).

## 3. Measured collector

The core measures calls and typing. A run prints these counters in `frame.measures`:
`calls_total`, `calls_resolved`, `calls_partial`, `calls_builtin`, `calls_external`,
`calls_unresolved`, `unresolved_self`, `unresolved_attribute`, `unresolved_name`,
`unresolved_dynamic`, `typing_positions`, `untyped_private_accesses`.

A budget that the run does not measure gives the gap `budget.unmeasured`, exit 3
([AD-1090](architecture/decisions/ad-1090-baseline-1-4-0-compares-the-three-call-and-type-budgets.md)).

## 4. Baseline and budgets (retired)

The baseline file, its `unknowns` list and the measurement budgets (`declarations.measurement_budgets`)
are retired in 5.0. A rising measure used to fail against the baseline; the replacement is the
verdicts of the rules (the cycle rules, `limit`, and the coupling and facade budgets). A numeric
ratchet is not carried into 5.0. Delete `--baseline` and `--write-baseline` from the gate script.

## 5. Report output and Studio

`archkeel report --output report.json` writes the JSON frame (`--format json`, the default).
`archkeel report --output report.md --format markdown` writes a Markdown guide of the components,
responsibilities, requirements and layer orders. Without `--output`, no file is written.
For interactive views, run `archkeel studio`.

## 6. Steps for the CE gate

1. Delete the baseline file and its two options from the gate script.
2. Replace each `report --input ... --only architecture --full` line with `archkeel report --json`.
3. Replace each `report --output ... --json` line with `archkeel report --json`, or with
   `archkeel report --output report.json` for a file.
4. Read the keys of section 2 in the gate script.

## 7. Migrate a 4.x contract (`architecture-contract.json`)

No command converts a 4.x contract to 5.0. 5.0 reads only the node files `.archkeel.json`
(the contract tree). It never reads `architecture-contract.json` or `scan.contract`. Do the steps
by hand:

1. Keep `architecture-contract.json` in the working tree as a reference. 5.0 ignores it.
2. Delete the line `contract = "..."` from the `[scan]` table of `archkeel.toml`. The refusal
   `RETIRED FORMAT: scan.contract was removed` ends with this step. If a 4.x contract was saved
   as `.archkeel.json`, rename that file too.
3. Draft the nodes in a new, empty folder: `archkeel init --out /absolute/path/draft`. The path must
   be absolute and canonical. Use `--area FOLDER` when the repository has more than one language
   area (the message `the repository has 2 language areas` names them). `init` replaces no file.
   Without `--area`, `init` drafts Python, Rust, TypeScript, Dart, Java and Kotlin projects. With
   `--area` it drafts Python and Rust areas only. For another area, write the root node by hand
   (see "Write the root node by hand") and go on with step 5.
4. Copy the `.archkeel.json` files from the draft folder into the repository, in the same
   relative places. Do not copy its `archkeel.toml` over yours.
5. Move the intent of the 4.x file into the nodes. Use `archkeel contract edit` or MCP
   `contract_edit` ([onboarding](onboarding.md#3-decide-mcp-first-for-coding-agents)): the
   responsibilities (`add_responsibility`), the allowed dependencies (`add_grant`) and the rules
   (`add_rule`). The 4.x file lists the old values. The draft of `init` holds the responsibility
   `TODO`. It stays until `remove_responsibility` removes it.
6. Run `archkeel validate --json`. A contract that has no rule gives UNKNOWN (exit 3) with the
   gap `the contract has no rule that the core decides`. It stays so after you add a
   responsibility or remove the `TODO`. The gap names what is missing: a rule that the core decides (`add_rule`).

Without step 3 and 4, a run says `the core cannot read the contract .archkeel.json`: the root
node does not exist yet.

### Move a child contract beside its code

1. Move the child `.archkeel.json` into the folder that contains its code.
2. Keep the same component ID and paths relative to the repository root.
3. If two contracts need the same folder, put their code in separate folders or combine the contracts.
4. Check that the component has the intended parent in the new location.
5. Run `archkeel validate --text`.

### Write the root node by hand

Create `.archkeel.json` in the repository root with this text. Each `responsibilities` entry is
one sentence that a person has decided. `archkeel contract edit` adds the next ones.

```json
{
  "schema": "archkeel-contract-6",
  "id": "shop",
  "responsibilities": ["Own the shop."],
  "contract_mode": "structural"
}
```

## Commands the guide runs

The test runs each line of the next block in a new fixture folder, in the order of the lines. The
comment is the exit code that the line must give.

```text
archkeel --version                                          # exit 0
archkeel validate --json                                    # exit 3
archkeel report --json                                      # exit 3
archkeel report --output report.json                        # exit 3
archkeel report --output report.md --format markdown        # exit 3
archkeel report --input architecture.json --only architecture --full --json  # exit 2
```
