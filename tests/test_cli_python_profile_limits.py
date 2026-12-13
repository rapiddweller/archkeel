# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-644: a profile limit holds only what reads the part that it limits, through the release core.

Consumer: a CI job that reads the row of each rule. The Python collector decides no
unread constructs. Each such limit
keeps its own rule UNKNOWN; the rules on the import edges and the
files decide. A violation that the scan sees stays FAIL, and a hidden construct never passes:
Python runs the truth of each plant.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any, NamedTuple

import pytest
from test_cli_native_python_imports import RULE, edit_json, project, rows, verdict
from test_cli_python_gap_effects import FILES, RULES

CONSTRUCT = {
    **RULE,
    "id": "NO-GETATTR",
    "kind": "forbidden_construct",
    "source": "app",
    "constructs": ["getattr"],
    "allowed_sources": [],
    "exact_sources": [],
}
# A hiding form of `setattr` is in the page: the survey cannot prove its absence there (#1537).
UNREAD_CONSTRUCT = {**CONSTRUCT, "id": "NO-SETATTR", "constructs": ["setattr"]}
# Prints `True` when `app.client.page` really calls the builtin `getattr` (the hidden construct).
CALLS_GETATTR = (
    "import ast, pathlib; tree = ast.parse(pathlib.Path('src/app/client/page.py').read_text()); "
    "print(any(isinstance(n, ast.Call) and getattr(n.func, 'id', '') == 'getattr' "
    "for n in ast.walk(tree)))"
)
# Prints `True` when importing `app.client.page` loads `app.service.secret` (the seen violation).
LOADS_SECRET = "import sys, app.client.page; print('app.service.secret' in sys.modules)"


class Plant(NamedTuple):
    files: dict[str, str]
    # The limited rules that the contract adds.
    extra: list[dict[str, Any]]
    # The rows that are not PASS, with their status. Each other rule is PASS.
    open: dict[str, str]
    # The text that the row of each held rule names.
    why: dict[str, str]
    # Python code that prints `True` when the hidden or seen fact is real.
    truth: str = ""


GETATTR_PAGE = (
    "import app.service.model as model\nVALUE = getattr(model, 'VALUE')\n"
    "def hides(table):\n    return table['setattr']\n"
)
PLANTS = {
    # Before AD-644 the construct limit held every rule of the run.
    "construct": Plant(
        {"src/app/client/page.py": GETATTR_PAGE},
        [CONSTRUCT, UNREAD_CONSTRUCT],
        {"NO-GETATTR": "FAIL"},
        {},
        truth=CALLS_GETATTR,
    ),
    "construct beside a seen violation": Plant(
        {"src/app/client/page.py": "import app.service.secret\n" + GETATTR_PAGE},
        [CONSTRUCT, UNREAD_CONSTRUCT],
        {"NO-GETATTR": "FAIL", "CLIENT-NO-SECRET": "FAIL"},
        {},
        truth=LOADS_SECRET,
    ),
}


def scanned(binary: Path, root: Path, plant: Plant) -> dict[str, Any]:
    path = project(root, {**FILES, **plant.files}, contract_rules=[*RULES, *plant.extra])
    # The helper grants the package `app.service`; a plant that imports a submodule needs its port.
    ports = ["app.service", "app.service.model", "app.service.secret"]
    edit_json(path, "src/app/service/.archkeel.json", lambda node: node.update(modules=ports))
    edit_json(
        path,
        "src/app/client/.archkeel.json",
        lambda node: node["requires"][0].update(modules=ports),
    )
    return verdict(binary, path)


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_profile_limit_holds_only_what_reads_it(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    plant = PLANTS[name]
    result = scanned(release_core, tmp_path, plant)
    frame = result["frame"]
    decided = [rule["id"] for rule in [*RULES, *plant.extra]]
    expected = {rule: plant.open.get(rule, "PASS") for rule in decided}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "PASS"
    if name in {"construct", "construct beside a seen violation"}:
        expected["WINDOWS-ACCEPTED"] = "FAIL"
        assert any(
            window["cause"].startswith("escaped_value:")
            for window in frame["windows"]["WINDOWS-ACCEPTED"]
        )
    for kind in ("hasattr", "delattr", "string_literal_compare"):
        expected[f"PYTHON-DEFAULT/app/{kind}"] = "PASS"
    assert rows(result) == expected, frame["explained"]
    for rule, text in plant.why.items():
        assert text in frame["explained"][rule], frame["explained"][rule]
    # A limited part never lets the run pass.
    expected_status = "FAIL" if "FAIL" in plant.open.values() else "UNKNOWN"
    assert result["status"] == expected_status, result
    if plant.truth:
        done = subprocess.run(
            [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, 'src'); {plant.truth}"],
            cwd=tmp_path,
            capture_output=True,
            text=True,
            check=True,
        )
        assert done.stdout.strip() == "True", done


def test_the_python_collector_does_not_claim_a_nominal_selector_inventory(
    release_core: Path, tmp_path: Path
) -> None:
    rule = {
        **CONSTRUCT,
        "id": "NO-SELECTED-COMPARE",
        "constructs": ["string_literal_compare"],
        "selector": {
            "receiver": "app.client.page.Connection",
            "member": "state",
            "role": "equality",
            "literal": "forbidden",
        },
    }
    source = (
        "class Connection:\n    state = 'ready'\n"
        "def check(value: Connection):\n    return value.state == 'forbidden'\n"
    )
    root = project(
        tmp_path, {**FILES, "src/app/client/page.py": source}, contract_rules=[*RULES, rule]
    )
    result = verdict(release_core, root)
    assert rows(result)[rule["id"]] == "UNKNOWN"
    assert (
        "collector does not report a complete construct selector inventory"
        in result["frame"]["explained"][rule["id"]]
    )


def _trojan_horse(source: str) -> bool:
    """A computed name, or a reference to an access form that is no call, is a trojan horse gap
    (AD-1053, AD-1058): the scan is incomplete before the construct rule says anything."""
    return any(
        mark in source
        for mark in (
            "__getattribute__('__' +",
            "f = getattr",
            "f = vars",
            "getattr(item, '__dict__')",
        )
    )


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("def check():\n    assert False\n", "FAIL"),
        ("def check():\n    return True\n", "PASS"),
        ("exec('assert False')\n", "PASS"),
        ("from builtins import exec as run\nrun('assert False')\n", "PASS"),
    ],
)
def test_assert_construct_has_evidence_and_runtime_text_keeps_a_window(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-ASSERT", "constructs": ["assert"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-ASSERT"] == expected, result["frame"]["explained"]
    if "exec" in source:
        assert result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    if expected == "FAIL":
        frame = result["frame"]
        evidence = frame["details"]["NO-ASSERT"][0]["evidence"]
        [site] = [frame["locations"][item] for item in evidence]
        assert {"path": "src/app/client/page.py", "line": 2}.items() <= site.items()


def test_assert_uses_its_function_owner_and_exact_line(release_core: Path, tmp_path: Path) -> None:
    rule = {
        **CONSTRUCT,
        "id": "NO-ASSERT",
        "source": "app.client.page",
        "constructs": ["assert"],
        "allowed_sources": ["app.client.page.Allowed"],
    }
    source = (
        "class Allowed:\n"
        "    def check(self):\n"
        "        assert True\n"
        "class Forbidden:\n"
        "    def check(self):\n"
        "        assert False\n"
    )
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-ASSERT"] == "FAIL"
    frame = json.dumps(result["frame"])
    assert "app.client.page.Forbidden.check" in frame
    assert "app.client.page.Allowed.check" not in frame
    details = result["frame"]["details"]["NO-ASSERT"]
    evidence = details[0]["evidence"]
    [site] = [result["frame"]["locations"][item] for item in evidence]
    assert {"path": "src/app/client/page.py", "line": 6}.items() <= site.items()


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("try:\n    pass\nexcept:\n    pass\n", "FAIL"),
        ("try:\n    pass\nexcept Exception:\n    pass\n", "FAIL"),
        ("try:\n    pass\nexcept (ValueError, Exception):\n    pass\n", "FAIL"),
        ("def check():\n    return True\n", "PASS"),
        ("E = Exception\ntry:\n    pass\nexcept E:\n    pass\n", "UNKNOWN"),
        ("try:\n    pass\nexcept ValueError:\n    pass\n", "UNKNOWN"),
        ("Exception = ValueError\ntry:\n    pass\nexcept Exception:\n    pass\n", "UNKNOWN"),
        (
            "try:\n    pass\nexcept ValueError:\n    pass\ntry:\n    pass\nexcept:\n    pass\n",
            "FAIL",
        ),
    ],
)
def test_broad_handler_is_proven_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-BROAD-EXCEPT", "constructs": ["broad_except"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-BROAD-EXCEPT"] == expected, result["frame"]["explained"]
    if expected == "UNKNOWN":
        assert (
            "a written form can hide a site of" in result["frame"]["explained"]["NO-BROAD-EXCEPT"]
        )
    if expected == "FAIL":
        frame = result["frame"]
        evidence = frame["details"]["NO-BROAD-EXCEPT"][0]["evidence"]
        assert frame["locations"][evidence[0]]["path"] == "src/app/client/page.py"


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("value = vars(item)\n", "FAIL"),
        ("value = 1\n", "PASS"),
        ("f = vars\nvalue = f(item)\n", "UNKNOWN"),
        ("f = vars\n", "UNKNOWN"),
        ("vars = other\nvalue = vars(item)\n", "UNKNOWN"),
        # #1537: a call of another name hides nothing; the module has no form that can hide `vars`.
        ("value = f(item)\n", "PASS"),
        ("value = vars(item)\nother = f(item)\n", "FAIL"),
    ],
)
def test_vars_call_is_proven_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-VARS", "constructs": ["vars"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-VARS"] == expected, result["frame"]["explained"]
    if expected == "UNKNOWN":
        text = result["frame"]["explained"]["NO-VARS"]
        wanted = (
            "incomplete scope" if _trojan_horse(source) else "a written form can hide a site of"
        )
        assert wanted in text, text
    if expected == "FAIL":
        frame = result["frame"]
        evidence = frame["details"]["NO-VARS"][0]["evidence"]
        assert {"path": "src/app/client/page.py", "line": 1}.items() <= (
            frame["locations"][evidence[0]].items()
        )


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("value = item == 'ready'\n", "FAIL"),
        ("value = b'ready' != item\n", "FAIL"),
        ("value = low < item == 'ready'\n", "FAIL"),
        ("value = 1\n", "PASS"),
        ("value = helper('ready')\n", "PASS"),
        # Not claimed: a module constant compared with `==` reads FAIL. It holds now (UNKNOWN).
        ("READY = 'ready'\nvalue = item == READY\n", "UNKNOWN"),
        ("from provider import READY\nvalue = item == READY\n", "UNKNOWN"),
        ("value = item in tokens\n", "UNKNOWN"),
        ("value = item.startswith('ready')\n", "UNKNOWN"),
        ("predicate = item.startswith\n", "UNKNOWN"),
        ("from operator import eq as compare\nvalue = compare(item, 'ready')\n", "UNKNOWN"),
        ("match item:\n    case ['ready' | b'done']: pass\n", "FAIL"),
        ("value = item in ('ready', 'done')\n", "FAIL"),
        ("value = item not in {other, b'done'}\n", "FAIL"),
        ("value = item in ['ready']\n", "FAIL"),
        ("value = item in {'ready': 1}\n", "FAIL"),
        ("value = 'ready' in tokens\n", "FAIL"),
        ("value = item < ''\n", "FAIL"),
        ("value = item == ''\n", "PASS"),
        ("value = b'' != item\n", "PASS"),
        ("value = item == '' or item == 'ready'\n", "FAIL"),
        ("value = item in ('', 'ready')\n", "FAIL"),
        ("value = item is not 'done'\n", "FAIL"),
        ("value = item is State.READY\n", "UNKNOWN"),
        ("value = item is None\n", "PASS"),
        ("value = amount > 0\n", "PASS"),
        ("value = 0 == 'zero'\n", "FAIL"),
        ("value = item.attr is f'{z}'\n", "UNKNOWN"),
        ("value = item is f'ready'\n", "FAIL"),
        ("READY = 'ready'\nvalue = item is READY\n", "UNKNOWN"),
        ("match item:\n    case {'id': value}: pass\n", "FAIL"),
        ("match item:\n    case {b'id': value}: pass\n", "FAIL"),
        ("if __name__ == '__main__': run()\n", "PASS"),
        ("if '__main__' != __name__: run()\n", "PASS"),
        ("if __name__ == 'other': run()\n", "FAIL"),
        ("if mode == '__main__': run()\n", "FAIL"),
        ("if platform == 'linux': run()\n", "FAIL"),
        ("import sys\nif sys.platform == 'linux': run()\n", "FAIL"),
        ("import os\nif os.name == 'posix': run()\n", "FAIL"),
        ("if mode == 'fast': a()\nelif mode == 'slow': b()\n", "FAIL"),
    ],
)
def test_literal_comparison_is_proven_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == expected, result["frame"]["explained"]
    if expected == "UNKNOWN":
        assert (
            "a written form can hide a site of string_literal_compare"
            in result["frame"]["explained"]["NO-STRING-COMPARE"]
        )
    if expected == "FAIL":
        frame = result["frame"]
        evidence = frame["details"]["NO-STRING-COMPARE"][0]["evidence"]
        site = {"path": "src/app/client/page.py", "line": len(source.splitlines())}
        assert site.items() <= frame["locations"][evidence[0]].items()


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("value = getattr(item, 'name')\n", "FAIL"),
        ("value = 1\n", "PASS"),
        ("f = getattr\nvalue = f(item, 'name')\n", "UNKNOWN"),
        ("f = getattr\n", "UNKNOWN"),
        ("getattr = other\nvalue = getattr(item, 'name')\n", "UNKNOWN"),
        ("value = f(item, 'name')\n", "PASS"),
        ("value = getattr(item, 'name')\nother = f(item)\n", "FAIL"),
    ],
)
def test_getattr_call_is_proven_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-GETATTR", "constructs": ["getattr"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-GETATTR"] == expected, result["frame"]["explained"]
    if expected == "UNKNOWN":
        text = result["frame"]["explained"]["NO-GETATTR"]
        wanted = (
            "incomplete scope" if _trojan_horse(source) else "a written form can hide a site of"
        )
        assert wanted in text, text
    if expected == "FAIL":
        frame = result["frame"]
        evidence = frame["details"]["NO-GETATTR"][0]["evidence"]
        assert {"path": "src/app/client/page.py", "line": 1}.items() <= (
            frame["locations"][evidence[0]].items()
        )


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("from typing import Any\nx: Any = None\n", "FAIL"),
        ("import typing\ndef f(x: typing.Any): pass\n", "FAIL"),
        ("from typing import Any\ndef f() -> list[Any]: pass\n", "FAIL"),
        ("from typing import Any\nx = Any\n", "PASS"),
        ("from typing import Any as Opaque\nx: Opaque = None\n", "FAIL"),
        ("x: 'Any' = None\n", "UNKNOWN"),
        # Not claimed: a local class named `Any` reads PASS. The survey now holds it (UNKNOWN):
        # a written form can hide a site of `any_annotation` (finding for the Compiler owner).
        ("class Any: pass\nx: Any = None\n", "UNKNOWN"),
        ("Any = object\nx: Any = None\n", "UNKNOWN"),
        ("from typing import Any\nclass Any: pass\nx: Any = None\n", "UNKNOWN"),
        ("from typing import Any\ndef f():\n    Any = 1\nx: Any = None\n", "UNKNOWN"),
        ("from typing import *\nx: Any = None\n", "FAIL"),
        ("if TYPE_CHECKING:\n    from typing import Any\nx: Any = None\n", "FAIL"),
    ],
)
def test_opaque_annotations_are_reported_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-ANY", "constructs": ["any_annotation"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-ANY"] == expected, result["frame"]["explained"]
    if expected == "FAIL":
        frame = result["frame"]
        assert frame["details"]["NO-ANY"][0]["evidence"]


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("value = __import__('os')\n", "FAIL"),
        ("value = __import__(name)\n", "FAIL"),
        ("from importlib import import_module\nvalue = import_module('os')\n", "FAIL"),
        ("import importlib as lib\nvalue = lib.import_module('os')\n", "FAIL"),
        ("from importlib import import_module as load\nvalue = load(name)\n", "FAIL"),
        ("loader = __import__\nvalue = loader(name)\n", "UNKNOWN"),
        ("__import__ = other\nvalue = __import__(name)\n", "UNKNOWN"),
        (
            "from importlib import import_module\n"
            "import_module = other\nvalue = import_module(name)\n",
            "UNKNOWN",
        ),
        ("value = 1\n", "PASS"),
    ],
)
def test_dynamic_import_is_reported_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-DYNAMIC", "constructs": ["dynamic_import"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-DYNAMIC"] == expected, result["frame"]["explained"]


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("from typing import cast\nvalue = cast(int, obj)\n", "FAIL"),
        ("import typing as t\nvalue = t.cast(int, obj)\n", "FAIL"),
        ("from typing_extensions import cast as c\nvalue = c(int, obj)\n", "FAIL"),
        ("from typing import cast\ncast = other\nvalue = cast(int, obj)\n", "UNKNOWN"),
        ("value = other(int, obj)\n", "PASS"),
    ],
)
def test_cast_is_reported_or_left_unknown(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    rule = {**CONSTRUCT, "id": "NO-CAST", "constructs": ["cast"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-CAST"] == expected, result["frame"]["explained"]
