# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The help of the command line: one text for the tool and one for each command (AD-432).

Each text names the options of its command, the output rule, the one exit table and two examples.
The exit table comes from `core_exit`, so the help and the header cannot disagree.
"""

from __future__ import annotations

from typing import Final

from .core_arguments import RELEASE
from .core_exit import table_lines
from .core_frame import CoreCommand as Command

_OUTPUT: Final = """\
Output: in a terminal, a short text summary (verdict first, then violations, then the causes
that hold rules, each group with a count). `--json` prints one JSON object, also in a terminal.
Without a terminal (a pipe or a file) the default is JSON; `--text` asks for text there.
`--all` lists every item instead of the first few. `--verbose` adds the core binary and digest.
For a CI log use `--summary`: at most fifteen lines of text in any case (the verdict and its exit
code, the errors, the top jobs, a few violations), also when stdout is a pipe or a file."""
_COMMON: Final = """\
  --root PATH     Project root. Default: the folder of the configuration (or the folder
                  that its [scan] root names); without --config, the nearest archkeel.toml
                  in the Git work tree, else the top of the work tree.
  --config PATH   Configuration file, read from the current folder (below --root when it
                  is given). Default: archkeel.toml. The header names the root and the file.
  --json          Print JSON also in a terminal.
  --text          Print text also without a terminal.
  --summary       Print at most fifteen lines of text: for a CI log.
  --distinct-unknown  Exit 3 for a completed, consistent UNKNOWN result. Refusals exit 2.
  --all           List every violation, rule and gap, not the first few of each group.
  --no-color      Disable ANSI color in text output.
  --verbose       Also print the core binary, its engine and its code digest.
  --no-init       Accepted for compatibility. Verification never drafts files.
                  With an existing scan configuration, use archkeel studio --discovery
                  (or archkeel explore --discovery) to inspect observed structure.
  --timings FILE  Write the seconds of the core phases (prepare, collect, validate, evaluate,
                  render, join) to this JSON file. The output and the verdict do not change.
                  It creates a new file and never replaces one: use a new name for each run."""
_VALIDATE: Final = """\
usage: archkeel validate [--root PATH] [--config PATH] [--system] [--timings FILE]
                         [--json | --text | --summary] [--all] [--no-color]
                         [--verbose] [--distinct-unknown]

Check the contract of a repository. The Rust core decides each run; this command prints it.

options:
{common}

{output}

Verification requires a contract. Use `archkeel init` to draft it, then review the draft.

exit codes:
{table}

options of the system run:
  --system   Check the contract tree as one system: --config names the archkeel.toml of any part,
             and the core finds the other parts from the root (for example --config
             alpha/src/a/archkeel.toml). It is no part of another system.

examples:
  archkeel validate
  archkeel validate --summary     # in CI: a short log, the exit code decides the job
  archkeel validate --text
"""
_REPORT: Final = """\
usage: archkeel report [--root PATH] [--config PATH] [--system]
                       [--output FILE [--format json|markdown]] [--topology] [--timings FILE]
                       [--json | --text | --summary] [--all] [--no-color] [--verbose]
                       [--distinct-unknown]

Print the frame of the core as a report. With --output, write one file and print one line.
Verification requires a contract. Use `archkeel init` to draft it, then review the draft.

options:
{common}
  --system        Check the contract tree as one system: --config names the archkeel.toml of
                  any part, and the core finds the other parts from the root.
  --output FILE   Write the report to this file. No file is written by default.
  --format FORMAT With --output: json (default) or markdown (a guide of the components,
                  requirements and layer orders).
  --topology      Add the bounded topology to the printed result (the JSON field `topology`,
                  and a count line in text).

{output}
With --output and no --json or --text, the command prints one line: the verdict and the file.

exit codes (the same as validate):
{table}

examples:
  archkeel report --output report.json
  archkeel report --output report.md --format markdown
"""
_EXPLORE: Final = """\
usage: archkeel explore [PATH | --root PATH] [--config PATH] [--system | --discovery | --target]
                        [--port PORT] [--no-open] [--json | --text]

Open ArchKeel Studio for a local snapshot or contract target.
`explore` is a compatibility alias. PATH and --root select the repository; use only one.
Discovery requires a scan configuration and shows observed source and layout groups.
The Explorer binds to 127.0.0.1 and reads a snapshot of the repository.
Press Ctrl-C to stop the server.

  --root PATH    Read the project at PATH.
  --config PATH  Select a project configuration (archkeel.toml).
  --port PORT    Use this local port. Default: choose a free port.
  --no-open      Print the local URL without opening a browser.
  --system       Verify all parts of the contract tree as one system.
  --discovery    Collect observations without reading a contract or giving a verdict.
  --target       Show the declared contract tree without collecting source or giving a verdict.
  --json         Print one JSON object with the local URL.
  --text         Print the local URL and snapshot path as plain text.

The command exits 0 after the Explorer stops, or 2 if it cannot start.
"""
_SKILL: Final = """\
usage: archkeel skill install {{claude,codex}} [--root PATH] [--json]

Install the instructions of the agent skill into a repository, for Claude Code or Codex.

exit codes:
  0  installed
  2  not installed (a wrong argument or a path that cannot be written)

examples:
  archkeel skill install claude
  archkeel skill install codex --root ../service
"""
_INIT: Final = """\
usage: archkeel init [--out FOLDER] [--area FOLDER] [--root PATH] [--json]
       archkeel init --from-snapshot SNAPSHOT --out FOLDER [--root PATH] [--json]

Draft a first contract of a Cargo workspace or Python project: archkeel.toml, and the draft
intent through the Core's one writer (`init_contract`, then `add_component` for each crate or
package directory; every responsibility is a TODO). The writer authorizes nothing: the review of
the revision does. It replaces no file and starts no scan. TypeScript, Dart, and single-crate Rust
layouts are refused by name for now. It prints text; --json prints JSON.
If you already have a scan configuration, use `archkeel studio --discovery` to inspect
the observed structure without a contract.

--out names the folder to write into (the root by default). The draft is one node for the
repository and one for each crate folder of a Cargo workspace or physical package/subpackage folder
of a Python project (--area names the folder when the repository has several areas). Each text
that a person must write is TODO. The documents hold no grant and authorize nothing.
--from-snapshot reads the snapshot of that run, collects nothing, and writes the sidecar
.archkeel.draft.json into FOLDER: a proposed grant for each import across two components, a proposed
operation only where the snapshot proves its route, and each gap. The Core never reads the sidecar.
A file that exists in FOLDER stops the draft: it replaces nothing.

exit codes:
  0  drafted
  2  nothing drafted (a file exists, or the layout is not one that init can read)

examples:
  archkeel init
  archkeel init --root ../service
  archkeel init --out draft --area native
  archkeel init --from-snapshot ~/.cache/archkeel/explorer/<repo>/<key>.sqlite3 --out draft
"""
_CHECK: Final = """\
usage: archkeel check

`check` is not available in ArchKeel 5.0 yet. Release {release} cannot read a 5.0 config.
Use `archkeel validate --json` for the verdict. Nothing runs; the exit code is 2.
"""
_RULES: Final = """\
usage: archkeel rules [--json | --text]

List the rule forms and language support of the installed core. This command needs no
project and starts no scan. It prints short text by default. Use --json for the fields,
window kinds, built-in rules and declaration forms.
"""
CONTRACT_OPERATIONS: Final = """\
typed edit operations (`edit` JSON object; unknown fields are refused):
  init_contract                 {op, id, responsibilities: [str, ...]}  (expected_revision: "none")
  add_component                 {op, directory, id, responsibilities: [str, ...]}
  add_responsibility            {op, component, text}
  remove_responsibility         {op, component, text}
  add_forbidden_responsibility  {op, component, text}
  remove_forbidden_responsibility {op, component, text}
  add_interface                 {op, component, id, operation: {name, binding?, ...}}
  remove_interface              {op, component, id}
  add_operation                 {op, component, interface, operation: {name, binding?, ...}}
  set_operation                 {op, component, interface, operation: {name, binding?, ...}}
  remove_operation              {op, component, interface, name}
  add_type                      {op, component, data_type: {kind, name, ...}}
  set_type                      {op, component, data_type: {kind, name, ...}}
  remove_type                   {op, component, name}
  add_grant                     {op, component, grant: {component, rationale, through: [...], ...}}
  set_grant                     {op, component, grant: {component, rationale, through: [...], ...}}
  remove_grant                  {op, component, provider}
  add_rule                      {op, rule: {id, kind, rationale, provenance, ...}}
  set_rule                      {op, rule: {id, kind, rationale, provenance, ...}}
  remove_rule                   {op, id}
  set_layer                     {op, component, layer: str | null}
  set_lifecycle                 {op, component, lifecycle: "planned" | null}
  set_layout                    {op, positions: [{id, x, y}, ...]}

identifier formats:
  ItemBinding (`binding`):    module.path:Symbol (e.g. app.orders:create_order; never bare module)
  OperationRef (`through[]`): interface.operation (e.g. orders.create_order; [] for none)"""
_TOOL: Final = """\
usage: archkeel <command> [options]

ArchKeel checks the architecture of a repository against its contract. The Rust core decides
each run; this command line prints the result.

commands:
  validate   Check the contract: PASS, FAIL or UNKNOWN. `archkeel validate --help` lists options.
  report     Print the same result as a report; with --output, write JSON or Markdown.
  rules      List the supported rule forms, built-in rules and declarations.
  studio     Open ArchKeel Studio for a local snapshot or contract target (--target).
  init       Draft archkeel.toml and a first contract from the folder layout.
  contract   Edit the marker-6 contract through the Core: revision, edit (writes draft intent).
  skill      Install the agent skill: archkeel skill install {{claude,codex}}

{output}

exit codes:
{table}

Run `archkeel <command> --help` for the options and examples of one command.
  --version       Print the version.
"""


def help_for(command: Command | None) -> str:
    """The help of one command, or of the tool for `None`."""
    table = "\n".join(table_lines())
    fields = {"common": _COMMON, "output": _OUTPUT, "table": table}
    if command is Command.VALIDATE:
        return _VALIDATE.format(**fields)
    if command is Command.REPORT:
        return _REPORT.format(**fields)
    if command is Command.RULES:
        return _RULES
    if command is Command.EXPLORE:
        return _EXPLORE
    if command is Command.STUDIO:
        return _EXPLORE.replace("usage: archkeel explore", "usage: archkeel studio", 1)
    if command is Command.SKILL:
        return _SKILL.format()
    if command is Command.INIT:
        return _INIT
    if command is None:
        return _TOOL.format(**fields)
    return _CHECK.format(release=RELEASE)
