# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1780: a written call can violate ownership without resolving its implementation."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import verdict
from test_cli_python_call_owner import STORE, _python, call_owner_project

DIRECT = "from app.service import Store\n\ndef run():\n    return Store().page()\n"
TARGET = "app.service.Store.page"
WRITE = STORE.replace("        return", "        self.seen = True\n        return")
INIT = "    def __init__(self):\n        self.page = lambda: 'other'\n"
AFTER = """\
from app.service import Store

def run(callback):
    result = Store().page()
    callback(Store)
    return result
"""
OTHER = STORE.replace("Store", "Other").replace("'store'", "'other'")
EXPOSE = "\ndef expose(callback):\n    callback(Store)\n"
REPLACE = (
    "from app import service, client\n"
    "def replace(cls):\n"
    "    cls.__new__ = lambda _: service.Other()\n"
)


@pytest.mark.parametrize(
    ("caller", "expose", "program"),
    [
        (DIRECT, EXPOSE, "service.expose(replace)\nassert client.run() == 'other'"),
        (
            AFTER,
            EXPOSE,
            "service.expose(replace)\nassert client.run(replace) == 'other'",
        ),
        (
            AFTER.replace(
                "    result = Store().page()\n    callback(Store)",
                "    callback(Store)\n    result = Store().page()",
            ),
            "",
            "assert client.run(replace) == 'other'",
        ),
    ],
    ids=["callback-first", "other-escape-beside-late-escape", "earlier-statement"],
)
def test_a_callback_can_replace_the_constructor_before_the_call(
    release_core: Path, tmp_path: Path, caller: str, expose: str, program: str
) -> None:
    root = call_owner_project(tmp_path, STORE + "\n" + OTHER + expose, caller, TARGET)
    _python(root / "src", REPLACE + program)
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]
    assert not frame["violations"].get("OWN-PAGE")


@pytest.mark.parametrize("member", ["page", "__new__"])
def test_a_class_write_in_another_module_keeps_the_call_open(
    release_core: Path, tmp_path: Path, member: str
) -> None:
    root = call_owner_project(tmp_path, STORE + "\n" + OTHER, DIRECT, TARGET)
    replacement = "'other'" if member == "page" else "Other()"
    (root / "src/app/patch.py").write_text(
        f"from app.service import Other, Store\n\nStore.{member} = lambda _: {replacement}\n",
        encoding="utf-8",
    )
    _python(root / "src", "import app.patch\nfrom app.client import run\nassert run() == 'other'")
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]
    assert not frame["violations"].get("OWN-PAGE")


def test_written_calls_do_not_complete_a_different_ownership_rule(
    release_core: Path, tmp_path: Path
) -> None:
    root = call_owner_project(tmp_path, STORE, AFTER, "app.other.Other.page", source="app.client")
    (root / "src/app/other.py").write_text(STORE.replace("Store", "Other"), encoding="utf-8")
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]
    assert "a selected call has no exact target" in frame["explained"]["OWN-PAGE"]


@pytest.mark.parametrize(
    ("provider", "caller", "result"),
    [
        pytest.param(WRITE, DIRECT, "store", id="receiver-write"),
        pytest.param(WRITE + INIT, DIRECT, "other", id="own-initializer"),
        pytest.param(
            "class Base:\n" + INIT + WRITE.replace("Store:", "Store(Base):"),
            DIRECT,
            "other",
            id="inherited-initializer",
        ),
        pytest.param(
            WRITE + "    def __getattr__(self, name):\n        return lambda: 'other'\n",
            DIRECT,
            "store",
            id="getattr",
        ),
        pytest.param(
            WRITE + "    def __getattribute__(self, name):\n        return lambda: 'other'\n",
            DIRECT,
            "other",
            id="getattribute",
        ),
        pytest.param(
            "class Base:\n    def __getattribute__(self, name):\n        return lambda: 'other'\n"
            + WRITE.replace("Store:", "Store(Base):"),
            DIRECT,
            "other",
            id="base-hook",
        ),
        pytest.param(
            "class Meta(type):\n    pass\n" + WRITE.replace("Store:", "Store(metaclass=Meta):"),
            DIRECT,
            "store",
            id="metaclass",
        ),
        pytest.param(
            "def wrap(cls):\n    return cls\n\n@wrap\n" + WRITE,
            DIRECT,
            "store",
            id="decorated",
        ),
        pytest.param(
            "class Other:\n    def page(self):\n        return 'other'\n"
            + WRITE
            + "    def __new__(cls):\n        return Other()\n",
            DIRECT,
            "other",
            id="new-returns-another-class",
        ),
        pytest.param(
            WRITE,
            DIRECT.replace("def run():", "def run():\n    Store = Other")
            + "\nclass Other:\n    def page(self): return 'other'\n",
            "other",
            id="rebound-class",
        ),
        pytest.param(
            WRITE,
            DIRECT.replace("Store().page()", "(lambda: Store())().page()"),
            "store",
            id="computed-receiver",
        ),
    ],
)
def test_open_receiver_does_not_give_a_written_member_violation(
    release_core: Path, tmp_path: Path, provider: str, caller: str, result: str
) -> None:
    root = call_owner_project(tmp_path, provider, caller, TARGET)
    _python(root / "src", f"from app.client import run; assert run() == {result!r}")
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]
    assert not frame["violations"].get("OWN-PAGE")
