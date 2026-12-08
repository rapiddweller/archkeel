# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The survey reports `any_annotation` only for a proven `typing.Any` that nothing replaces (#1833).

CPython is the truth: a FAIL is allowed only where the annotation of `x` is the object that the
interpreter ships as `typing.Any`. A true `typing.Any` that the survey cannot prove stays UNKNOWN
(a named gap), never PASS. Each plant runs in CPython first, then against the release core.
"""

import subprocess
import sys
import typing
from pathlib import Path
from typing import NamedTuple

import pytest
from core_support import ROOT
from shop_system import shop_alone_verdict, shop_verdict
from test_cli_native_python_imports import rows, verdict
from v6_projects import project, rule

from tools.fixture_tree import fixture_tree

PAGE = "src/app/client/page.py"
FAIL = "FAIL"
UNKNOWN = "UNKNOWN"
PROBE = "p.__annotations__['x']"


class Case(NamedTuple):
    files: dict[str, str]
    expected: str
    # True when CPython says the annotation of `x` is the `typing.Any` of the standard library.
    is_typing_any: bool
    # Code of the repository that runs before the page is imported.
    before: str = ""
    probe: str = PROBE


def page(source: str, **others: str) -> dict[str, str]:
    return {
        PAGE: source,
        **{f"src/{name.replace('__', '/')}.py": text for name, text in others.items()},
    }


CASES = {
    # A proven typing.Any stays FAIL.
    "from-typing": Case(page("from typing import Any\nx: Any = None\n"), FAIL, True),
    "typing-attribute": Case(page("import typing\nx: typing.Any = None\n"), FAIL, True),
    "typing-alias": Case(page("import typing as t\nx: t.Any = None\n"), FAIL, True),
    # AD-1176: `from typing import *` brings `get_type_hints`, an evaluator: one site.
    "star-from-typing": Case(page("from typing import *\nx: Any = None\n"), UNKNOWN, True),
    "star-and-import": Case(
        page("from typing import *\nfrom typing import Any\nx: Any = None\n"), UNKNOWN, True
    ),
    "typing-import-under-if": Case(
        page("if True:\n    import typing\nx: typing.Any = None\n"), FAIL, True
    ),
    # Another object under the name or the attribute.
    "nested-class-attribute": Case(
        page("class Outer:\n    class Any: pass\nx: Outer.Any = None\n"), UNKNOWN, False
    ),
    "other-module-attribute": Case(
        page("import other\nx: other.Any = None\n", other="class Any: pass\n"), UNKNOWN, False
    ),
    "other-star": Case(
        page("from other import *\nx: Any = None\n", other="class Any: pass\n"), UNKNOWN, False
    ),
    "star-then-local-class": Case(
        page("from typing import *\nclass Any: pass\nx: Any = None\n"), UNKNOWN, False
    ),
    "typing-rebound": Case(
        page("import typing\nclass typing:\n    Any = 1\nx: typing.Any = None\n"), UNKNOWN, False
    ),
    "class-scope-shadow": Case(
        page("from typing import Any\nclass C:\n    Any = int\n    x: Any = None\n"),
        UNKNOWN,
        False,
        probe="p.C.__annotations__['x']",
    ),
    "relative-typing-module": Case(
        page("from . import typing as t\nx: t.Any = None\n", app__client__typing="Any = int\n"),
        UNKNOWN,
        False,
    ),
    # The four counter-probes of the review: a replaced typing module.
    "scanned-module-typing": Case(
        page("import typing as t\nx: t.Any = None\n", typing="Any = int\n"), UNKNOWN, False
    ),
    "scanned-module-typing-extensions": Case(
        page("import typing_extensions as te\nx: te.Any = None\n", typing_extensions="Any = int\n"),
        UNKNOWN,
        False,
    ),
    "write-through-alias": Case(
        page("import typing as t\nt.Any = int\nx: t.Any = None\n"), UNKNOWN, False
    ),
    "write-in-another-scanned-module": Case(
        page(
            "import app.client.patch\nimport typing\nx: typing.Any = None\n",
            app__client__patch="import typing\ntyping.Any = int\n",
        ),
        UNKNOWN,
        False,
    ),
    "sys-modules-module-type": Case(
        page(
            "import sys\nimport types\nfake = types.ModuleType('typing')\nfake.Any = int\n"
            "sys.modules['typing'] = fake\nimport typing as t\nx: t.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    "sys-modules-namespace": Case(
        page(
            "import sys\nimport types\nsys.modules['typing'] = types.SimpleNamespace(Any=int)\n"
            "import typing as t\nx: t.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    "write-outside-the-scan": Case(
        {
            **page("import typing\nx: typing.Any = None\n"),
            "scripts/patch.py": ("import typing\ntyping.Any = int\n"),
        },
        UNKNOWN,
        False,
        before="import scripts.patch; ",
    ),
    "write-with-a-computed-name": Case(
        page(
            "import typing\nname = 'A' + 'ny'\nsetattr(typing, name, int)\nx: typing.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    # The second review: the scan itself can change what `import typing` gives (#1835).
    "sys-modules-through-an-alias": Case(
        page(
            "import sys as s\nfrom types import SimpleNamespace\n"
            "s.modules['typing'] = SimpleNamespace(Any=int)\nimport typing as t\nx: t.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    "sys-modules-in-a-function": Case(
        page(
            "from types import SimpleNamespace\ndef patch():\n"
            "    from sys import modules as cache\n"
            "    cache['typing'] = SimpleNamespace(Any=int)\npatch()\n"
            "import typing as t\nx: t.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    "sys-path-before-a-local-typing": Case(
        {
            **page(
                "import sys\nsys.path.insert(0, 'hidden')\nimport typing as t\nx: t.Any = None\n"
            ),
            "hidden/typing.py": "Any = int\n",
        },
        UNKNOWN,
        False,
    ),
    # A path write leaves the import identity open.
    "unrelated-sys-use": Case(
        page("import sys\nARGS = sys.argv\nfrom typing import Any\nx: Any = None\n"), FAIL, True
    ),
    "path-append-of-a-clean-directory": Case(
        page(
            "import sys\nfrom pathlib import Path\n"
            "sys.path.append(str(Path(__file__).resolve().parents[1]))\n"
            "from typing import Any\nx: Any = None\n"
        ),
        UNKNOWN,
        True,
    ),
    "no-path-append": Case(
        page("import sys\nfrom pathlib import Path\nfrom typing import Any\nx: Any = None\n"),
        FAIL,
        True,
    ),
    # Named gaps: CPython says typing.Any, the survey has no sound basis and stays UNKNOWN.
    "local-class-then-star": Case(
        page("class Any: pass\nfrom typing import *\nx: Any = None\n"), UNKNOWN, True
    ),
    "aliased-any-in-container": Case(
        page("from typing import Any as Opaque\nx: list[Opaque]\n"),
        UNKNOWN,
        True,
        probe=f"{PROBE}.__args__[0]",
    ),
    "quoted-any-in-container": Case(
        page("from typing import Any\nx: list['Any']\n"),
        UNKNOWN,
        True,
        before="import typing; ",
        probe="typing.get_type_hints(p)['x'].__args__[0]",
    ),
    "typing-extensions-import": Case(
        page("from typing_extensions import Any\nx: Any = None\n"), UNKNOWN, True
    ),
    "typing-extensions-attribute": Case(
        page("import typing_extensions as te\nx: te.Any = None\n"), UNKNOWN, True
    ),
    # AD-1640: what changes `typing`. A store of `Any`, a replaced module and code that runs on a
    # shared or an unproved namespace are changes. A computed key can write any name.
    "assign-any": Case(
        page("import typing as t\nt.Any = object\nx: t.Any = None\n"), UNKNOWN, False
    ),
    "set-attribute": Case(
        page("import typing as t\nsetattr(t, 'Any', object)\nx: t.Any = None\n"), UNKNOWN, False
    ),
    "namespace-store": Case(
        page("import typing as t\nvars(t)['Any'] = object\nx: t.Any = None\n"), UNKNOWN, False
    ),
    "namespace-computed-key": Case(
        page("import typing as t\nkey = 'A' + 'ny'\nvars(t)[key] = object\nx: t.Any = None\n"),
        UNKNOWN,
        False,
    ),
    "sys-modules-literal-key": Case(
        page(
            "import sys\nimport types\nfake = types.ModuleType('typing')\nfake.Any = int\n"
            "sys.modules['typing'] = fake\nimport typing as t\nx: t.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    "exec-on-the-module-globals": Case(
        page(
            "import typing as t\ncode = 'import typing; typing.Any = int'\n"
            "exec(code, globals())\nx: t.Any = None\n"
        ),
        UNKNOWN,
        False,
    ),
    # Not a change, but a trojan horse site that no declaration bounds: no found use either.
    "exec-on-a-fresh-namespace": Case(
        page("from typing import Any\nexec('value = 1', {})\nx: Any = None\n"),
        UNKNOWN,
        True,
    ),
    "sys-modules-store-of-another-name": Case(
        page(
            "import sys\nsys.modules['cx_Oracle'] = object()\n"
            "from typing import Any\nx: Any = None\n"
        ),
        UNKNOWN,
        True,
    ),
    # A read of a namespace is no change, but its site is a trojan horse that a declaration bounds.
    "dict-splat-read": Case(
        page(
            "from typing import Any\nclass O:\n    def __init__(self):\n        self.a = 1\n"
            "value = dict(**O().__dict__)\nx: Any = None\n"
        ),
        UNKNOWN,
        True,
    ),
}


def cpython_says_typing_any(root: Path, case: Case) -> bool:
    for rel, text in case.files.items():
        (root / rel).parent.mkdir(parents=True, exist_ok=True)
        (root / rel).write_text(text)
    code = (
        f"import sys; sys.path[:0] = ['src', '.']; {case.before}"
        f"import app.client.page as p; print(repr({case.probe}))"
    )
    done = subprocess.run(
        [sys.executable, "-I", "-c", code], cwd=root, capture_output=True, text=True, check=True
    )
    return done.stdout.strip() == repr(typing.Any)


@pytest.mark.parametrize("name", CASES)
def test_cpython_truth_of_each_plant(tmp_path: Path, name: str) -> None:
    case = CASES[name]
    assert cpython_says_typing_any(tmp_path, case) is case.is_typing_any


def test_a_name_without_a_binder_is_unknown(release_core: Path, tmp_path: Path) -> None:
    no_any = rule("NO-ANY", "forbidden_construct", source="app", constructs=["any_annotation"])
    source = "from __future__ import annotations\nx: Any = None\n"
    root = project(tmp_path, "python", {PAGE: source, "src/app/__init__.py": ""}, rules=[no_any])
    result = verdict(release_core, root)
    assert rows(result)["NO-ANY"] == UNKNOWN, result["frame"]["explained"]


SHOP = ROOT / "fixtures/F-architecture"
SHOP_RULE = "CONSTRUCT-NO-ANY"
COMPARE_RULE = "CONSTRUCT-NO-STRING-LITERAL-COMPARE"


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("", ("UNKNOWN", "UNKNOWN")),
        ("from typing import Any\nitem: Any = None\n", ("FAIL", "UNKNOWN")),
        ("def ready(item: str) -> bool:\n    return item == 'ready'\n", ("UNKNOWN", "FAIL")),
    ],
    ids=["clean", "any-annotation", "string-compare"],
)
def test_shop_construct_absence_and_each_written_violation(
    release_core: Path, source: str, expected: tuple[str, str]
) -> None:
    """Per rule, on the shop alone: a written violation is found, and no rule that holds reads PASS.

    The old pins read PASS for the clean shop and for the rule that the probe does not touch. Both
    rules hold now: the survey does not record every site of `any_annotation` in
    `shop.app.maintenance` and of `string_literal_compare` in `shop.store.codec`. The hold is the
    safe direction; a written violation stays FAIL beside it.
    """
    compile(source, "shop/app/probe.py", "exec")
    with fixture_tree(SHOP) as root:
        if source:
            (root / "shop/app/probe.py").write_text(source)
        frame = shop_alone_verdict(release_core, root)["frame"]
    actual = (frame["rules"][SHOP_RULE][1], frame["rules"][COMPARE_RULE][1])
    assert actual == expected, frame["explained"]


@pytest.mark.parametrize(
    "source",
    [
        "",
        "from typing import Any\nitem: Any = None\n",
        "def ready(item: str) -> bool:\n    return item == 'ready'\n",
    ],
    ids=["clean", "any-annotation", "string-compare"],
)
def test_a_system_run_never_decides_a_construct_rule_without_its_receipt(
    release_core: Path, source: str
) -> None:
    """Per rule: the system frame holds both construct rows at UNKNOWN, so a written violation
    never reads PASS and a clean shop never reads PASS either.

    Not claimed (finding for the join): the system frame carries no construct receipt
    (`unknown_kinds: no_receipt`), so a system run decides no `forbidden_construct` rule.
    """
    compile(source, "shop/app/probe.py", "exec")
    with fixture_tree(SHOP) as root:
        if source:
            (root / "shop/app/probe.py").write_text(source)
        frame = shop_verdict(release_core, root)["frame"]
    for rule_id in (SHOP_RULE, COMPARE_RULE):
        assert frame["rules"][rule_id] == ["forbidden_construct", "UNKNOWN"], frame["explained"]
        assert frame["unknown_kinds"][rule_id] == "no_receipt"


@pytest.mark.parametrize(
    "source",
    [
        'import typing\nclass __doc__: pass\nclass C:\n    "typing.Any"\n    x: __doc__\n',
        "import typing\nclass _C__x: pass\nclass C:\n    __x = 'typing.Any'\n    x: _C__x\n",
    ],
    ids=["implicit-docstring", "private-name-mangling"],
)
def test_implicit_class_binding_cannot_borrow_a_module_type(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    probe = Case(
        page(source),
        UNKNOWN,
        True,
        before="import typing; ",
        probe="typing.get_type_hints(p.C)['x']",
    )
    assert cpython_says_typing_any(tmp_path, probe)
    no_any = rule("NO-ANY", "forbidden_construct", source="app", constructs=["any_annotation"])
    files = {"src/app/__init__.py": "", PAGE: source}
    root = project(tmp_path / "plant", "python", files, rules=[no_any])
    result = verdict(release_core, root)
    # A written `typing.Any` reads FAIL on the same tree, so the UNKNOWN is the probe's effect.
    control = project(
        tmp_path / "control",
        "python",
        {"src/app/__init__.py": "", PAGE: "import typing\nx: typing.Any = None\n"},
        rules=[no_any],
    )
    assert rows(verdict(release_core, control))["NO-ANY"] == FAIL
    assert rows(result)["NO-ANY"] == UNKNOWN, result["frame"]["explained"]
