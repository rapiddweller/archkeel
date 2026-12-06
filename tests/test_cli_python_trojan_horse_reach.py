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

from corpus_support import REPOSITORY, Case, materialized
from test_cli_native_python_imports import project, rows, verdict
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
    binary: Path,
    root: Path,
    files: dict[str, str],
    declared: list[dict[str, Any]],
    *,
    version: str = "3.15.0",
) -> dict[str, Any]:
    """The verdict of the project with `files` and the trojan horse declarations `declared`."""
    project(root, {**FILES, **files}, contract_rules=RULES)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = version
    # AD-1054: a contract older than 3.20.0 spells the key `door_reach` and the form `door`.
    old = tuple(int(part) for part in version.split(".")) < (3, 20, 0)
    key = "door_reach" if old else "trojan_horse_reach"
    records = [
        {
            ("door" if old and name == "trojan_horse" else name): value
            for name, value in item.items()
        }
        for item in declared
    ]
    contract["declarations"] = {key: records}
    path.write_text(json.dumps(contract))
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "reach"], check=True, env=GIT)
    return verdict(binary, root)


def with_statement(
    binary: Path,
    root: Path,
    files: dict[str, str],
    record: dict[str, Any],
    version: str = "3.20.0",
) -> dict[str, Any]:
    """`record` with the `statement` hash that the collector states for its site (AD-1480).

    The hash is read from the row of the unmatched record that carries a wrong hash, as a person
    who drafts the record reads it.
    """
    probe = scanned(binary, root, files, [record | {"statement": "0" * 16}], version=version)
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


def test_root_reach_does_not_supply_a_dependency_to_a_mount(release_core: Path) -> None:
    fixture = "fixtures/F-architecture"
    root_path = "architecture-contract.json"
    mount_path = "shop/store/architecture-contract.json"
    source_path = "shop/store/sqlite.py"
    module, target = "shop.store.sqlite", "shop.store.codec"
    code = (REPOSITORY / fixture / source_path).read_text() + '\nPROBE = eval("1")\n'
    root_rule = "ROOT-REACH-PROBE"
    mount_rule = "store:MOUNT-REACH-PROBE"
    rule = {
        "kind": "forbidden_dependency",
        "source": module,
        "target": target,
        "include_type_checking": True,
        "rationale": "Keep maintenance separate from the codec.",
        "provenance": ["docs/architecture/shop.md"],
        "decided_by": "architect",
    }

    def scan(placement: str | None = None, *, written: bool = False) -> dict[str, Any]:
        contract = json.loads((REPOSITORY / fixture / root_path).read_text())
        inside = json.loads((REPOSITORY / fixture / mount_path).read_text())
        contract["schema_version"] = "3.20.0"
        inside["schema_version"] = "3.20.0"
        contract["rules"].append(rule | {"id": root_rule})
        inside["rules"].append(rule | {"id": "MOUNT-REACH-PROBE"})
        contracts = {root_path: contract, mount_path: inside}
        if placement is not None:
            contracts[placement].setdefault("declarations", {})["trojan_horse_reach"] = [
                declaration(
                    id="R-PROBE",
                    module=module,
                    line=len(code.splitlines()),
                    loads=[target],
                    covers=["shop"],
                    provenance=["docs/architecture/shop.md"],
                )
            ]
        files = {
            root_path: json.dumps(contract),
            mount_path: json.dumps(inside),
            source_path: code + (f"import {target}\n" if written else ""),
        }
        with materialized(Case("mounted-reach", fixture, files=files)) as root:
            return verdict(release_core, root)

    control, declared = scan(), scan(root_path)
    assert rows(control)[root_rule] == rows(control)[mount_rule] == "PASS"
    assert rows(declared)[root_rule] == "FAIL"
    assert rows(declared)[mount_rule] == "PASS"
    before, after = control["frame"], declared["frame"]
    before_holds = before.get("rule_holds", {})
    [applied] = after["trojan_horse_reach"]
    assert applied["id"] == "R-PROBE"
    [finding] = after["details"][root_rule]
    assert finding["evidence_origin"] == "declared"
    assert (finding["source"], finding["target"]) == (module, target)
    assert mount_rule not in after["details"]
    assert after["fail_from_declared_reach"][root_rule] == ["R-PROBE"]
    assert mount_rule not in after["fail_from_declared_reach"]
    assert after.get("rule_holds", {}).get(mount_rule) == before_holds.get(mount_rule)
    assert after["rule_windows"][mount_rule] == before["rule_windows"][mount_rule]
    assert after["rule_windows"][mount_rule]["count"] == 1

    mounted, observed = scan(mount_path), scan(mount_path, written=True)
    [refused] = [
        gap for gap in mounted["frame"]["gaps"] if gap["kind"] == "trojan_horse_reach.inside"
    ]
    pointer = f"{mount_path}/declarations/trojan_horse_reach/0"
    assert refused["subject"] == f"hygiene:trojan_horse_reach.inside:{pointer}:R-PROBE"
    for result in (control, declared, mounted, observed):
        assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    for result, expected in ((mounted, "PASS"), (observed, "FAIL")):
        frame = result["frame"]
        assert rows(result)[root_rule] == rows(result)[mount_rule] == expected
        assert "trojan_horse_reach" not in frame
        for rule_id in (root_rule, mount_rule):
            assert rule_id not in frame.get("fail_from_declared_reach", {})
            assert rule_id not in frame.get("premises", {})
            assert frame["rule_windows"][rule_id] == before["rule_windows"][rule_id]
            assert frame.get("rule_holds", {}).get(rule_id) == before_holds.get(rule_id)
    assert all(rule_id not in mounted["frame"]["details"] for rule_id in (root_rule, mount_rule))
    [root_import] = observed["frame"]["details"][root_rule]
    [mount_import] = observed["frame"]["details"][mount_rule]
    assert root_import["evidence_origin"] == mount_import["evidence_origin"] == "observed"
    assert root_import["fact_ids"] == mount_import["fact_ids"]
    assert root_import["evidence"] == mount_import["evidence"]


def test_the_native_self_check_declares_no_trojan_horse_reach() -> None:
    """AD-1051: ArchKeel checks itself with proofs only; a declaration there needs an owner."""
    contract = json.loads(Path("native/architecture-contract.json").read_text())

    assert not (contract.get("declarations") or {}).get("trojan_horse_reach")
