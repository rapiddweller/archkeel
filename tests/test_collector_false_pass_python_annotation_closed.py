# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2156, #2157, AD-1176: a module that evaluates annotations holds one dynamic-code site.

Consumer: `archkeel validate`. `app.consumer` may not depend on `app.lib`. `app/lib` appends a line
to a counter file when CPython loads it. Each plant makes CPython 3.12 load it (the counter is 1),
so the rule `NO-LIB` must be UNKNOWN or FAIL, never PASS. Each control makes CPython leave the
counter at 0. The call that evaluates annotations is the site: the rule is UNKNOWN, and PASS only
under a declaration of that site. A plant may bring more files of the project.
"""

from __future__ import annotations

import json
import shutil
import textwrap
from pathlib import Path

import pytest
from core_support import runtime_status
from python_annotation_binding_plants import BINDING_PLANTS
from python_annotation_class_plants import CLASS_PLANTS
from python_interface_plants import Plant, build
from rust_repository import rule
from test_cli_exact_runtime_window_approval import _approve, _sites
from test_collector_false_pass_python_annotation_routes import _counter
from test_collector_false_pass_python_trojan_attribute import _verdict

pytestmark = pytest.mark.skipif(shutil.which("python3.12") is None, reason="Python is the oracle")

IMPORT = "__import__('app.lib')"
HEAD = "import types\nimport typing\n\n\n"
HINTS = "\n\ntry:\n    typing.get_type_hints(K)\nexcept Exception:\n    pass\n"
USE = "\n\nclass K:\n    x: {ref}\n"


def consumer(body: str, ref: str, head: str = HEAD) -> str:
    return head + body + USE.format(ref=ref) + HINTS


CFG = {"src/app/cfg.py": f's = "{IMPORT}"\n'}
PLANTS = {
    "receiver taint behind an unrelated held attribute": (
        consumer(
            f"class C:\n    s = 'int'\n\n\nbox = types.SimpleNamespace(s=str(\"{IMPORT}\"))\n",
            "box.s",
        ),
        {},
    ),
    "TypeVar bound is a string": (
        consumer(f"T = typing.TypeVar('T', bound=\"{IMPORT}\")\n", "T.__bound__"),
        {},
    ),
    "class attribute rebound by a store": (
        consumer(f"class C:\n    s = 'int'\n\n\nC.s = str(\"{IMPORT}\")\n", "C.s"),
        {},
    ),
    "class attribute set by a computed setattr": (
        consumer(
            f"class C:\n    s = 'int'\n\n\nname = 's'.strip()\nsetattr(C, name, \"{IMPORT}\")\n",
            "C.s",
        ),
        {},
    ),
    "name written through globals()": (
        consumer(f"globals()['s'] = \"{IMPORT}\"\n", "s"),
        {},
    ),
    "parameter used as annotation": (
        HEAD
        + "def make(s):\n    class K:\n        x: s\n\n    return K\n\n\n"
        + f'K = make("{IMPORT}")\n'
        + HINTS,
        {},
    ),
    "string of another module by from-import": (consumer("from app.cfg import s\n", "s"), CFG),
    "string of another module by module attribute": (
        consumer("import app.cfg as cfg\n", "cfg.s"),
        CFG,
    ),
    "string of another module by a relative import": (
        consumer("from .cfg import s\n", "s"),
        CFG,
    ),
    "string of another module through a re-export": (
        consumer("from app.mid import s\n", "s"),
        {**CFG, "src/app/mid.py": "from app.cfg import s\n"},
    ),
    "standard attribute written by another module": (
        consumer("import app.patch\nimport inspect\n", "inspect.Signature"),
        {"src/app/patch.py": f'import inspect\n\ninspect.Signature = "{IMPORT}"\n'},
    ),
    "standard name from-imported after a write": (
        consumer("import app.patch\nfrom inspect import Signature\n", "Signature"),
        {"src/app/patch.py": f'import inspect\n\ninspect.Signature = "{IMPORT}"\n'},
    ),
    "standard attribute set by setattr": (
        consumer("import app.patch\nimport inspect\n", "inspect.Signature"),
        {"src/app/patch.py": f'import inspect\n\nsetattr(inspect, "Signature", "{IMPORT}")\n'},
    ),
    "standard attribute set by a computed setattr": (
        consumer("import app.patch\nimport inspect\n", "inspect.Signature"),
        {
            "src/app/patch.py": "import inspect\n\nname = 'Sig' + 'nature'\n"
            f'setattr(inspect, name, "{IMPORT}")\n'
        },
    ),
    "string of another module through an alias": (
        consumer("from app.cfg import s as t\n", "t"),
        CFG,
    ),
}


def source(text: str) -> str:
    """A plant from plain text: `PAYLOAD` stands for the string that imports `app.lib`."""
    return HEAD + textwrap.dedent(text).replace("PAYLOAD", f'"{IMPORT}"') + HINTS


def bare(text: str) -> str:
    """A plant without the `get_type_hints` call of `source`: only `_evaluate` is the evaluator."""
    return HEAD + textwrap.dedent(text).replace("PAYLOAD", f'"{IMPORT}"')


SCOPES = {
    "scanned module member written by another module": (
        consumer(
            "import app.cfg as cfg\ncfg.s = str(PAYLOAD)\n".replace("PAYLOAD", f'"{IMPORT}"'),
            "cfg.s",
        ),
        {"src/app/cfg.py": "s = 'int'\n"},
    ),
    "class of another module written by its consumer": (
        consumer('from app.cfg import C\nC.s = str("' + IMPORT + '")\n', "C.s"),
        {"src/app/cfg.py": "class C:\n    s = 'int'\n"},
    ),
    "postponed annotation reads the module globals": (
        "from __future__ import annotations\n\n"
        + source(
            """
            s = str(PAYLOAD)


            def make():
                s = 'int'

                def f(x: s):
                    pass

                return f


            K = make()
            """
        )
    ),
    "module of a standard alias re-exported by a scanned module": (
        consumer(
            'from app.cfg import alias\nalias.AbstractContextManager = str("' + IMPORT + '")\n',
            "contextlib.AbstractContextManager",
            HEAD + "import contextlib\n",
        ),
        {"src/app/cfg.py": "import contextlib as alias\n"},
    ),
    "re-exported module alias with two possible modules": (
        consumer(
            'from app.cfg import alias\nalias.AbstractContextManager = str("' + IMPORT + '")\n',
            "contextlib.AbstractContextManager",
            HEAD + "import contextlib\n",
        ),
        {
            "src/app/cfg.py": "if True:\n    import contextlib as alias\n"
            "else:\n    import inspect as alias\n"
        },
    ),
    "evaluation keyword through a ** expansion": source(
        """
        import inspect


        class K:
            x: str(PAYLOAD)


        inspect.get_annotations(K, **{'eval_str': True})
        """
    ),
    "evaluator reached through an alias": source(
        """
        import inspect


        class K:
            x: str(PAYLOAD)


        read = inspect.get_annotations
        read(K, eval_str=True)
        """
    ),
    "Signature.from_callable evaluates": source(
        """
        import inspect


        class K:
            x: str(PAYLOAD)


        def f(a: str(PAYLOAD)): ...


        inspect.Signature.from_callable(f, eval_str=True)
        """
    ),
    "signature through a ** expansion": source(
        """
        import inspect


        class K:
            x: str(PAYLOAD)


        def f(a: str(PAYLOAD)): ...


        inspect.signature(f, **{'eval_str': True})
        """
    ),
    "ForwardRef._evaluate called on the class": bare(
        """
        import typing


        r = typing.ForwardRef(str(PAYLOAD))
        typing.ForwardRef._evaluate(r, {}, {}, recursive_guard=frozenset())
        """
    ),
    "_evaluate called on an attribute of a holder": bare(
        """
        import typing


        box = typing.NamedTuple('Box', [('ref', object)])(typing.ForwardRef(str(PAYLOAD)))
        box.ref._evaluate({}, {}, recursive_guard=frozenset())
        """
    ),
}

PLANTS.update(SCOPES)
PLANTS.update({name: source(text) for name, text in BINDING_PLANTS.items()})
PLANTS.update({name: source(text) for name, text in CLASS_PLANTS.items()})
CONTROLS = {
    "nine equal texts": (consumer("s = 'int'\n" * 9, "s"), {}),
    "class of another module": (
        consumer("from app.cfg import T\n", "T"),
        {"src/app/cfg.py": "class T:\n    pass\n"},
    ),
    "clean text of another module": (
        consumer("from app.cfg import s\n", "s"),
        {"src/app/cfg.py": "s = 'int'\n"},
    ),
    "module attribute class of another module": (
        consumer("import app.cfg as cfg\n", "cfg.T"),
        {"src/app/cfg.py": "class T:\n    pass\n"},
    ),
    "standard names without a write": (
        consumer(
            "import inspect\nimport contextlib\n", "inspect.Signature | contextlib.AsyncExitStack"
        ),
        {},
    ),
    "class of the standard decorator": (
        consumer(
            "import dataclasses\n\n\n@dataclasses.dataclass\nclass C:\n    n: int = 0\n\n\n",
            "C",
        ),
        {},
    ),
    "typing alias": (consumer("Alias = typing.Optional[int]\n", "Alias"), {}),
    "name of a parameter elsewhere": (
        HEAD + "def f(list):\n    return list\n\n\nclass K:\n    x: list[int]\n" + HINTS,
        {},
    ),
}


def _plant(entry: str | tuple[str, dict[str, str]]) -> tuple[str, dict[str, str]]:
    return (entry, {}) if isinstance(entry, str) else entry


def _root_with(tmp: Path, source: str, files: dict[str, str]) -> Path:
    root = tmp / "repo"
    root.mkdir(parents=True)
    extra = {"src/app/lib/__init__.py": "value = 1\n", **files}
    build(root, Plant("trojan", source, ("app.lib",), extra))
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    forbidden = rule("NO-LIB", "forbidden_dependency", source="app.consumer", target="app.lib")
    forbidden["include_type_checking"] = True
    forbidden["provenance"] = ["docs/target.md"]
    contract["rules"] = [forbidden]
    path.write_text(json.dumps(contract))
    return root


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_binding_the_rule_cannot_close_is_never_pass(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    source, files = _plant(PLANTS[name])
    root = _root_with(tmp_path, source, files)
    assert _counter(root) == 1, "CPython must load app.lib once: the plant is real"
    frame = _verdict(root, release_core, monkeypatch)["frame"]

    assert runtime_status(frame, "NO-LIB") in {"FAIL", "UNKNOWN"}, frame


def _declaration(source: str) -> dict[str, object]:
    line = next(n for n, text in enumerate(source.splitlines(), 1) if "get_type_hints(K)" in text)
    return {
        "id": "T-1",
        "module": "app.consumer",
        "name": "typing.get_type_hints",
        "line": line,
        "loads": [],
        "changes": [],
        "rationale": "The annotations of K are types of the product.",
        "provenance": ["docs/target.md"],
    }


@pytest.mark.parametrize("name", sorted(CONTROLS))
def test_a_declaration_does_not_close_a_clean_annotation_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    source, files = CONTROLS[name]
    root = _root_with(tmp_path / "a", source, files)
    assert _counter(root) == 0, "CPython must leave app.lib unloaded: the control is clean"
    frame = _verdict(root, release_core, monkeypatch)["frame"]
    assert frame["rules"]["NO-LIB"][1] == "PASS", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame

    root = _root_with(tmp_path / "b", source, files)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.20.0"
    contract["declarations"] = {"trojan_horse_reach": [_declaration(source)]}
    path.write_text(json.dumps(contract))
    frame = _verdict(root, release_core, monkeypatch)["frame"]
    assert frame["rules"]["NO-LIB"][1] == "PASS", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame


def test_written_door_and_opaque_window_are_decided_separately(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    literal = _root_with(tmp_path / "literal", "__import__('app.lib')\n", {})
    frame = _verdict(literal, release_core, monkeypatch)["frame"]
    assert frame["rules"]["NO-LIB"][1] == "FAIL", frame

    opaque = _root_with(
        tmp_path / "opaque", "def load(name):\n    return __import__(name)\n", {}
    )
    frame = _verdict(opaque, release_core, monkeypatch)["frame"]
    assert frame["rules"]["NO-LIB"][1] == "PASS", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    sites = _sites(frame, "src/app/consumer.py", "dynamic_import")
    _approve(opaque, "dynamic_import", sites)
    frame = _verdict(opaque, release_core, monkeypatch)["frame"]
    assert frame["rules"]["NO-LIB"][1] == "PASS", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"
