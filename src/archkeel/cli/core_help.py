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
  --all           List every violation, rule and gap, not the first few of each group.
  --verbose       Also print the core binary, its engine and its code digest.
  --no-init       Accepted for compatibility. Verification never drafts files.
                  With an existing scan configuration, use archkeel explore --discovery
                  to inspect observed structure.
  --timings FILE  Write the seconds of the core phases (prepare, collect, validate, evaluate,
                  render, join) to this JSON file. The output and the verdict do not change.
                  It creates a new file and never replaces one: use a new name for each run."""
_VALIDATE: Final = """\
usage: archkeel validate [--root PATH] [--config PATH] [--baseline FILE | --write-baseline FILE]
                         [--timings FILE] [--json | --text | --summary] [--all] [--verbose]

Check the contract of a repository. The Rust core decides each run; this command prints it.

options:
{common}
  --baseline FILE        Compare with this baseline file below the root, in both directions: a
                         new gap or violation, and an accepted item that is gone, exit 1.
  --write-baseline FILE  Write the baseline of this run to this file below the root.
                         A baseline records UNKNOWN items; it does not decide them.

{output}

Verification requires a contract. Use `archkeel init` to draft it, then review the draft.

exit codes:
{table}
  With --baseline, the core decides the code: a difference exits 1 and an accepted UNKNOWN
  exits 2. A scan or command that could not run, and a file that was not written, exit 1
  with --baseline and 2 without it, because exit 2 with a baseline means that every UNKNOWN is
  accepted.

examples:
  archkeel validate
  archkeel validate --summary     # in CI: a short log, the exit code decides the job
  archkeel validate --baseline archkeel-baseline.json --text
"""
_REPORT: Final = """\
usage: archkeel report [--root PATH] [--config PATH] [--output FILE [--format html|json|markdown]]
                       [--part-of DOCUMENT [--system-href URL]]
                       [--topology] [--timings FILE] [--json | --text | --summary] [--all]
                       [--verbose]

Print the frame of the core as a report. With --output, write one file and print one line.
Verification requires a contract. Use `archkeel init` to draft it, then review the draft.

options:
{common}
  --output FILE   Write the report to this file. No file is written by default.
  --format FORMAT With --output: html (default, a page with the architecture), json, or
                  markdown (a guide of the components, requirements and layer orders).
  --topology      Add the bounded topology to the printed result (the JSON field `topology`,
                  and a count line in text). The HTML page always draws the architecture.
  --part-of DOCUMENT
                  With an HTML --output: the system document that names this configuration as
                  one part. The page then reads "<part> of <system>".
  --system-href URL
                  With --part-of: the link from this page to the page of the system.

{output}
With --output and no --json or --text, the command prints one line: the verdict and the file.

exit codes (the same as validate):
{table}

examples:
  archkeel report --output report.html
  archkeel report --json --topology
"""
_EXPLORE: Final = """\
usage: archkeel explore [PATH | --root PATH] [--config PATH] [--discovery | --target]
                        [--port PORT] [--no-open] [--json | --text]

Open the architecture whiteboard and native report for the same local snapshot.
`explore` is a compatibility alias. PATH and --root select the repository; use only one.
Discovery requires a scan configuration and shows observed source and layout groups.
The Explorer binds to 127.0.0.1 and reads a snapshot of the repository.
Press Ctrl-C to stop the server.

  --root PATH    Read the project at PATH.
  --config PATH  Select a project configuration or system document.
  --port PORT    Use this local port. Default: choose a free port.
  --no-open      Print the local URL without opening a browser.
  --discovery    Collect observations without reading a contract or giving a verdict.
  --target       Show the declared contract tree without collecting source or giving a verdict.
  --json         Print one JSON object with the local URL.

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
usage: archkeel init [--root PATH] [--json]
                     [--preset layered --layers OUTER,...,INNER]
                     [--preset hexagonal --layers OUTER,...,INNER --adapters A,B,...]
       archkeel init --out FOLDER [--area FOLDER] [--root PATH] [--json]
       archkeel init --from-snapshot SNAPSHOT --out FOLDER [--root PATH] [--json]

Draft the files of a first contract below the root: archkeel.toml, a contract of open decisions
(every decision is a TODO) and its provenance page. It reads the folder layout only: the
top-level Python packages (or the subpackages of the one package), the crates of a Cargo workspace,
the packages of a package.json workspace, a TypeScript or Dart project. A repository with
several of these gets a system document with one part for each. It replaces no file and
starts no scan. It prints text; --json prints JSON.
If you already have a scan configuration, use `archkeel studio --discovery` to inspect
the observed structure without a contract.

--out alone drafts the marker-6 skeleton of the layout into FOLDER: one node for the repository, one
for each crate folder of a Cargo workspace (--area names the folder when the repository has several
areas). Each text that a person must write is TODO. The documents hold no grant. Adopt them as the
contract and run `archkeel explore`.
--from-snapshot reads the snapshot of that run, collects nothing, and writes the sidecar
.archkeel.draft.json into FOLDER: a proposed grant for each import across two components, a proposed
operation only where the snapshot proves its route, and each gap. The Core never reads the sidecar.
A file that exists in FOLDER stops the draft: it replaces nothing.

--preset adds rules of one shape to a draft of one language area. You name the components:
  layered     --layers lists components from the outermost to the innermost layer. An inner layer
              must not import an outer layer.
  hexagonal   --layers lists the core components (outermost first). --adapters lists two or more
              adapter components. The core must not import an adapter, and adapters must not
              import each other.
Each rule has a rationale. A name that the layout does not have refuses the draft.

exit codes:
  0  drafted
  2  nothing drafted (a file exists, or the layout is not one that init can read)

examples:
  archkeel init
  archkeel init --root ../service
  archkeel init --out draft --area native
  archkeel init --from-snapshot ~/.cache/archkeel/explorer/<repo>/<key>.sqlite3 --out draft
  archkeel init --preset layered --layers infra,app,domain
  archkeel init --preset hexagonal --layers app,domain --adapters db,web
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
_TOOL: Final = """\
usage: archkeel <command> [options]

ArchKeel checks the architecture of a repository against its contract. The Rust core decides
each run; this command line prints the result.

commands:
  validate   Check the contract: PASS, FAIL or UNKNOWN. `archkeel validate --help` lists options.
  report     Print the same result as a report; with --output, write an HTML page.
  rules      List the supported rule forms, built-in rules and declarations.
  studio     Open the local architecture whiteboard and report.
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
