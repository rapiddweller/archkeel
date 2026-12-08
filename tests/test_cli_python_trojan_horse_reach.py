# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-664: the declared reach of a trojan horse site, through the release core.

Consumer: a CI job that reads the row of each rule and the exit code. A trojan horse (`eval` of a
text
that the scan cannot see) holds each rule but the rules on the files. A contract can declare the
modules that one trojan horse may load or change. A matched declaration lets the rules decide, and
each
PASS that the trojan horse would hold says "PASS under the declared reach"; a declared load is
a real
edge; a declaration that matches no trojan horse is a problem and applies nothing. Python runs the
truth
of each trojan horse: the text that the trojan horse runs can load the module that a rule forbids.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

from test_cli_native_python_imports import edit_json, project, rows, verdict
from test_cli_python_gap_effects import FILES, RULES

# The trojan horse: the module evaluates a text of the environment when it is imported (line 2).
TROJAN_HORSE = "import os\nVALUE = eval(os.environ.get('DOOR', '1'))\n"
# The text that gives the name `app.service.model` the secret module.
SWAP = (
    "__import__('sys').modules.__setitem__('app.service.model', "
    "__import__('app.service.secret', fromlist=['KEY']))"
)
SITE = "D-EVAL (app.service.model:2 eval)"
GIT = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t",
}


def declaration(**fields: Any) -> dict[str, Any]:
    return {
        "id": "D-EVAL",
        "module": "app.service.model",
        "trojan_horse": "eval",
        "line": 2,
        "loads": [],
        "rationale": "The text is a formula of numbers.",
        "provenance": ["p"],
        **fields,
    }


def scanned(
    binary: Path, root: Path, files: dict[str, str], declared: list[dict[str, Any]]
) -> dict[str, Any]:
    """The verdict of the project with `files` and the trojan horse declarations `declared`."""
    made = project(root, {**FILES, **files}, contract_rules=RULES)
    # The helper grants the package `app.service`; the plants import its submodules and read
    # their constants, so `client` is granted the same ports.
    ports = ["app.service", "app.service.model", "app.service.secret"]
    constants = [
        {"name": "VALUE", "type": "int", "binding": "app.service.model:VALUE"},
        {"name": "KEY", "type": "int", "binding": "app.service.secret:KEY"},
    ]
    edit_json(
        made,
        "src/app/service/.archkeel.json",
        lambda node: node.update(modules=ports, constants=constants),
    )
    edit_json(
        made,
        "src/app/client/.archkeel.json",
        lambda node: node["requires"][0].update(modules=ports),
    )
    edit_json(
        made,
        ".archkeel.json",
        lambda data: data.update(declarations={"trojan_horse_reach": list(declared)}),
    )
    return verdict(binary, root)


def with_statement(
    binary: Path, root: Path, files: dict[str, str], record: dict[str, Any]
) -> dict[str, Any]:
    """`record` with the `statement` hash that the collector states for its site (AD-1480).

    The hash is read from the row of the unmatched record that carries a wrong hash, as a person
    who drafts the record reads it.
    """
    probe = scanned(binary, root, files, [record | {"statement": "0" * 16}])
    rows_ = [g for g in probe["gaps"] if g["kind"] == "trojan_horse_reach.unmatched"]
    assert rows_, probe["gaps"]
    # The row lists each site of the module with the name or the form: take the one in the scope.
    scope = record.get("scope", "")
    label = scope or "(module level)"
    sites = re.findall(
        r"scope (.+?) statement ([0-9a-f]{16})", rows_[0]["reason"].split("The module has: ")[-1]
    )
    match = next(((s, h) for s, h in sites if s == label), None)
    assert match, rows_[0]["reason"]
    return record | {"statement": match[1]}


def truth(root: Path, trojan_horse: str, code: str) -> str:
    """What Python prints for `code` when the trojan horse runs the text `trojan_horse`."""
    done = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, 'src'); {code}"],
        cwd=root,
        env={**os.environ, "DOOR": trojan_horse},
        capture_output=True,
        text=True,
        check=True,
    )
    return done.stdout.strip()


def assert_doors_pass_with_open_windows(result: dict[str, Any]) -> None:
    words = rows(result)
    assert words.pop("WINDOWS-ACCEPTED") == "FAIL"
    assert set(words.values()) == {"PASS"}, result
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_a_declared_load_is_a_real_edge_that_a_rule_can_forbid(
    release_core: Path, tmp_path: Path
) -> None:
    files = {"src/app/client/page.py": "import app.service.model as model\n" + TROJAN_HORSE}
    trojan_horse = declaration(module="app.client.page", line=3, loads=["app.service.secret"])
    result = scanned(release_core, tmp_path, files, [trojan_horse])
    assert rows(result)["CLIENT-NO-SECRET"] == "FAIL", result
    details = result["frame"]["details"]["CLIENT-NO-SECRET"]
    assert result["frame"]["trojan_horse_reach"][0]["possible_loads"] == ["app.service.secret"]
    assert {(row["source"], row["target"]) for row in details} == {
        ("app.client.page", "app.service.secret")
    }, details
    # The trojan horse can load what the declaration names.
    load = "import app.client.page, sys; print('app.service.secret' in sys.modules)"
    assert truth(tmp_path, "__import__('app.service.secret')", load) == "True"


# Not claimed (mounts are retired): a root declaration of reach does not supply a dependency to
# the rule of a mounted contract, and a declaration inside a mount is refused
# (`trojan_horse_reach.inside`).
# A nested node carries no rules and no declarations (its schema refuses them by name), so the
# tree has one place for a declaration: the root.


def test_the_native_self_check_declares_no_trojan_horse_reach() -> None:
    """AD-1051: ArchKeel checks itself with proofs only; a declaration there needs an owner."""
    contract = json.loads(Path("native/architecture-contract.json").read_text())

    assert not (contract.get("declarations") or {}).get("trojan_horse_reach")
