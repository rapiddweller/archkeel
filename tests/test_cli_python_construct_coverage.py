# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1537: a `forbidden_construct` rule on Python decides per module, through the release core.

The survey reads each construct of the vocabulary. A site is a FAIL. A module with no form that can
hide a site proves the absence, so the rule is PASS. A module with such a form (`f = hasattr`,
`import builtins`, `eval(..)`) holds only the rules that judge that module: not a rule of another
source, and not a module that the rule exempts.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import project, rows, verdict
from test_cli_python_gap_effects import FILES, RULES
from test_cli_python_profile_limits import CONSTRUCT, Plant, scanned
from test_cli_python_trojan_horse_reach import GIT, TROJAN_HORSE, declaration

PAGE = "src/app/client/page.py"

# For each construct: a site, a module with no form that can hide it, and forms that can hide it.
TABLE: dict[str, tuple[str, list[str]]] = {
    "hasattr": (
        "value = hasattr(item, 'name')\n",
        [
            "f = hasattr\n",
            "import builtins\n",
            "value = builtins.hasattr(item, 'name')\n",
            "value = eval('hasattr(item, 1)')\n",
            "value = ns['__builtins__']\n",
            "hasattr = other\nvalue = hasattr(item, 'name')\n",
        ],
    ),
    "setattr": (
        "setattr(item, 'name', 1)\n",
        [
            "f = setattr\n",
            "from builtins import setattr\n",
            "value = vars(__builtins__)['setattr']\n",
            "value = getattr(mod, 'setattr')\n",
        ],
    ),
    "delattr": (
        "delattr(item, 'name')\n",
        ["f = delattr\n", "value = globals()['delattr']\n", "value = o.delattr\n"],
    ),
    "eval": (
        "value = eval(text)\n",
        ["f = eval\n", "exec('value = eval(x)')\n", "value = o.eval(x)\n", "g = compile\n"],
    ),
    "exec": (
        "exec(text)\n",
        ["f = exec\n", "value = eval('exec(x)')\n", "o.exec(x)\n", "value = fn.__globals__\n"],
    ),
    "cast": (
        "from typing import cast\nvalue = cast(int, item)\n",
        [
            "from typing import cast as c\nf = c\n",
            "import typing\nf = typing.cast\n",
            "import typing\nf = typing\n",
            "from typing import *\n",
            "value = mod.cast(int, item)\n",
            "def f():\n    from typing import cast as k\n    return k(int, 1)\n",
        ],
    ),
    "dynamic_import": (
        "import importlib\nvalue = importlib.import_module(name)\n",
        [
            "import importlib\nf = importlib.import_module\n",
            "from importlib import import_module as m\nf = m\n",
            "f = __import__\n",
            "from importlib import *\n",
            "value = mod.import_module('x')\n",
        ],
    ),
    "dunder_dict": (
        "value = item.__dict__\n",
        ["value = getattr(item, '__dict__')\n", "value = table['__dict__']\n"],
    ),
}
CLEAN = [
    "value = 1\n",
    # A name in a table, a comparison and a mode are data: no lookup reads them.
    "NAMES = {'eval', 'hasattr', 'exec'}\nvalue = item in NAMES\n",
    "value = node.value == 'getattr'\n",
    "import ast\nvalue = ast.parse(text, mode='eval')\n",
    "# the type of the value is a note\nvalue = 1\n",
]


def _rule(rule_id: str, construct: str, **fields: Any) -> dict[str, Any]:
    return {**CONSTRUCT, "id": rule_id, "constructs": [construct], **fields}


def _row(binary: Path, root: Path, source: str, rule: dict[str, Any]) -> tuple[str, str]:
    result = scanned(binary, root, Plant({PAGE: source}, [rule], [], {}, {}))
    return rows(result)[rule["id"]], result["frame"]["explained"].get(rule["id"], "")


@pytest.mark.parametrize("construct", sorted(TABLE))
def test_a_site_is_a_fail_and_a_module_without_a_hiding_form_proves_the_absence(
    release_core: Path, tmp_path: Path, construct: str
) -> None:
    site, _ = TABLE[construct]
    rule = _rule("NO-CONSTRUCT", construct)
    assert _row(release_core, tmp_path / "site", site, rule)[0] == "FAIL"
    for number, clean in enumerate(CLEAN):
        row, why = _row(release_core, tmp_path / f"clean{number}", clean, rule)
        assert row == "PASS", (construct, clean, why)


@pytest.mark.parametrize("construct", sorted(TABLE))
def test_each_form_that_can_hide_a_site_leaves_the_rule_unknown_and_names_the_module(
    release_core: Path, tmp_path: Path, construct: str
) -> None:
    _, hiding = TABLE[construct]
    rule = _rule("NO-CONSTRUCT", construct)
    for number, source in enumerate(hiding):
        row, why = _row(release_core, tmp_path / f"hide{number}", source, rule)
        # A form that is also a site of the construct is a FAIL; no form is ever a PASS.
        assert row in {"UNKNOWN", "FAIL"}, (construct, source, why)
        if row == "UNKNOWN":
            assert "app.client.page" in why or "incomplete scope" in why, (source, why)


def test_a_hiding_form_holds_only_the_rule_that_judges_its_module(
    release_core: Path, tmp_path: Path
) -> None:
    source = "f = hasattr\n"
    here = _rule("NO-HASATTR-HERE", "hasattr", source="app.client")
    elsewhere = _rule("NO-HASATTR-ELSEWHERE", "hasattr", source="app.service")
    exempt = _rule("NO-HASATTR-EXEMPT", "hasattr", allowed_sources=["app.client"])
    exact = _rule("NO-HASATTR-EXACT", "hasattr", exact_sources=["app.client.page"])
    other = _rule("NO-GETATTR-HERE", "getattr", source="app.client")
    plant = Plant({PAGE: source}, [here, elsewhere, exempt, exact, other], [], {}, {})
    found = rows(scanned(release_core, tmp_path, plant))
    assert found["NO-HASATTR-HERE"] == "UNKNOWN"
    assert found["NO-HASATTR-ELSEWHERE"] == "PASS"
    assert found["NO-HASATTR-EXEMPT"] == "PASS"
    assert found["NO-HASATTR-EXACT"] == "PASS"
    # `f = hasattr` hides no `getattr` site: a rule on another construct is not held.
    assert found["NO-GETATTR-HERE"] == "PASS"


def test_a_site_beside_a_hiding_form_stays_a_fail(release_core: Path, tmp_path: Path) -> None:
    rule = _rule("NO-EVAL", "eval")
    assert _row(release_core, tmp_path, "value = eval(text)\ng = compile\n", rule)[0] == "FAIL"


def _cast_calls(source: str) -> int:
    """How often CPython calls `typing.cast` while it runs `source` (a counter replaces it)."""
    code = (
        "import typing\ncalls = []\n"
        "typing.cast = lambda tp, value: (calls.append(1), value)[1]\n"
        "exec(compile(open('page.py').read(), 'page.py', 'exec'), {})\nprint(len(calls))\n"
    )
    return int(_python(code, source))


def _python(code: str, source: str, **env: str) -> str:
    folder = Path(os.environ.get("TMPDIR", "/tmp"))
    run = subprocess.run(
        [sys.executable, "-I", "-c", code],
        capture_output=True,
        text=True,
        check=True,
        env={**os.environ, **env},
        cwd=_page(folder, source),
    )
    return run.stdout.strip()


def _page(folder: Path, source: str) -> Path:
    import tempfile

    work = Path(tempfile.mkdtemp(dir=folder))
    (work / "page.py").write_text(source)
    return work


NAMESPACE_ESCAPES = [
    "import typing\nvalue = typing.__dict__['cast'](int, 1)\n",
    "import typing\nvalue = typing.__getattribute__('cast')(int, 1)\n",
    "import typing\nvalue = getattr(typing, 'cast')(int, 1)\n",
    "import typing\nvalue = vars(typing)['cast'](int, 1)\n",
]


@pytest.mark.parametrize("source", NAMESPACE_ESCAPES)
def test_a_namespace_access_to_typing_hides_a_cast(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    # CPython: each form really calls `typing.cast`.
    assert _cast_calls(source) == 1
    row, why = _row(release_core, tmp_path, source, _rule("NO-CAST", "cast"))
    assert row in {"UNKNOWN", "FAIL"}, why
    # A plain attribute of `typing` is no hidden use.
    clean = "import typing\nx: typing.Any = 1\n"
    assert _row(release_core, tmp_path / "plain", clean, _rule("NO-CAST", "cast"))[0] == "PASS"


@pytest.mark.parametrize("direct", [True, False])
def test_a_rule_on_a_function_is_held_by_a_form_in_its_module(
    release_core: Path, tmp_path: Path, direct: bool
) -> None:
    body = "return c(int, 1)" if direct else "alias = c\n    return alias(int, 1)"
    source = f"from typing import cast as c\n\n\ndef f():\n    {body}\n"
    # CPython: `f` calls `typing.cast` in both forms.
    assert _cast_calls(source + "f()\n") == 1
    rule = _rule("NO-CAST-IN-F", "cast", source="app.client.page.f")
    row, why = _row(release_core, tmp_path, source, rule)
    # The call is a site (FAIL); the alias is a form that can hide one (UNKNOWN). Never PASS.
    assert row == ("FAIL" if direct else "UNKNOWN"), why


def test_a_declared_eval_site_still_hides_what_the_text_builds(
    release_core: Path, tmp_path: Path
) -> None:
    rules = [
        *RULES,
        _rule("NO-DICT", "dunder_dict"),
        _rule("NO-CAST", "cast"),
        _rule("NO-EXEC", "exec"),
    ]
    project(tmp_path, {**FILES, "src/app/service/model.py": TROJAN_HORSE}, contract_rules=rules)
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.15.0"
    contract["declarations"] = {"door_reach": [{**declaration(), "door": "eval"}]}
    contract["declarations"]["door_reach"][0].pop("trojan_horse")
    path.write_text(json.dumps(contract))
    subprocess.run(["git", "-C", str(tmp_path), "commit", "-qam", "reach"], check=True, env=GIT)
    result = verdict(release_core, tmp_path)
    found = rows(result)
    # The declaration applies: a rule that only the reach of the site can change passes under it.
    assert result["frame"].get("assumed"), result["frame"].keys()
    # The declaration bounds what the text loads: the rules on files and edges pass under it.
    assert found["NO-DICT"] == found["NO-CAST"] == found["NO-EXEC"] == "UNKNOWN", found
    # CPython: the text of the site builds a `__dict__` read that no declaration of reach bounds.
    out = _python(
        "import sys; sys.path.insert(0, '.'); exec(open('page.py').read())\nprint(VALUE)",
        "import os\nVALUE = eval(os.environ.get('DOOR', '1'))\n",
        DOOR="(lambda: 1).__dict__",
    )
    assert out == "{}"


@pytest.mark.parametrize("tail", ["", "value = 1\n"])
def test_a_type_ignore_comment_holds_the_rule_also_in_a_module_of_comments(
    release_core: Path, tmp_path: Path, tail: str
) -> None:
    # CPython and the type checkers read the comment in both modules.
    rule = _rule("NO-TYPE-IGNORE", "type_ignore")
    row, why = _row(release_core, tmp_path, "# type: ignore[attr-defined]\n" + tail, rule)
    assert row == "UNKNOWN", why


@pytest.mark.parametrize("source", ["app", "app.client.page"])
def test_a_callable_that_a_scanned_module_hands_on_hides_its_site_in_the_importer(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    helper = "from typing import cast as c\n"
    page = "from app.client.aliases import c\n\nvalue = c(int, 1)\n"
    # CPython: the page calls `typing.cast` through the alias of the helper.
    work = tmp_path / "run" / "app" / "client"
    work.mkdir(parents=True)
    for folder in (work.parent, work):
        (folder / "__init__.py").write_text("")
    (work / "aliases.py").write_text(helper)
    (work / "page.py").write_text(page)
    code = (
        "import typing\ncalls = []\n"
        "typing.cast = lambda tp, value: (calls.append(1), value)[1]\n"
        "import app.client.page\nprint(len(calls))\n"
    )
    done = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, '.'); {code}"],
        cwd=tmp_path / "run",
        capture_output=True,
        text=True,
        check=True,
    )
    assert done.stdout.strip() == "1"
    rule = _rule("NO-CAST", "cast", source=source)
    files = {"src/app/client/aliases.py": helper, PAGE: page}
    result = scanned(release_core, tmp_path / "scan", Plant(files, [rule], [], {}, {}))
    assert rows(result)["NO-CAST"] == "UNKNOWN", result["frame"]["explained"]["NO-CAST"]


COMPAT = "from typing import cast\n"
CHAINS = {
    "plain re-export": (
        {"compat": COMPAT, "page": "from app.client.compat import cast\n\nvalue = cast(int, 1)\n"},
        "a plain `from compat import cast` is a name that no alias form shows",
    ),
    "two hops": (
        {
            "compat": COMPAT,
            "hop": "from app.client.compat import cast\n",
            "page": "from app.client.hop import cast\n\nvalue = cast(int, 1)\n",
        },
        "the first module re-exports, the page imports from it",
    ),
    "renamed on import": (
        {
            "compat": COMPAT,
            "page": "from app.client.compat import cast as c\n\nvalue = c(int, 1)\n",
        },
        "the page binds the re-exported name to another name",
    ),
    "renamed and two hops": (
        {
            "compat": COMPAT,
            "hop": "from app.client.compat import cast as k\n",
            "page": "from app.client.hop import k\n\nvalue = k(int, 1)\n",
        },
        "the name changes at the first hop and the page imports the new name",
    ),
}


@pytest.mark.parametrize("name", sorted(CHAINS))
@pytest.mark.parametrize("source", ["app", "app.client.page"])
def test_a_plain_re_export_chain_of_cast_is_never_a_pass(
    release_core: Path, tmp_path: Path, name: str, source: str
) -> None:
    modules, _ = CHAINS[name]
    # CPython: the page calls `typing.cast` through the chain.
    run = tmp_path / "run"
    package = run / "app" / "client"
    package.mkdir(parents=True)
    for folder in (package.parent, package):
        (folder / "__init__.py").write_text("")
    for module, text in modules.items():
        (package / f"{module}.py").write_text(text)
    code = (
        "import typing\ncalls = []\n"
        "typing.cast = lambda tp, value: (calls.append(1), value)[1]\n"
        "import app.client.page\nprint(len(calls))\n"
    )
    done = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, '.'); {code}"],
        cwd=run,
        capture_output=True,
        text=True,
        check=True,
    )
    assert done.stdout.strip() == "1"
    files = {f"src/app/client/{module}.py": text for module, text in modules.items()}
    rule = _rule("NO-CAST", "cast", source=source)
    result = scanned(release_core, tmp_path / "scan", Plant(files, [rule], [], {}, {}))
    assert rows(result)["NO-CAST"] in {"FAIL", "UNKNOWN"}, result["frame"]["explained"]
