# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A caller that is not granted its provider never reads PASS, however the call is written.

`call_owner` is removed in 5.0. The surviving mechanism is `complete_requires` (a written import of
a component that no grant allows reads FAIL) and the windows (a reflective write or a computed
import reads FAIL at its site). Each plant of the old call-owner tests is run on the real core:
the verdict is never PASS. The control is a service that calls itself: no grant is needed, PASS.
Not claimed any more: the lexical allowances (`allowed_sources`, `exact_sources`) and the call
inside one function body of one module (the unit of a grant is an import of a component).
"""

from __future__ import annotations

from pathlib import Path

import pytest
from contract_projects import project, rule
from core_support import run

from archkeel.cli import core_only

STORE = "class Store:\n    def page(self):\n        return 'store'\n"
IMPORTED = (
    "from app.service import Store\n\ndef run():\n    store = Store()\n    return store.page()\n"
)
INJECTED = (
    "from app.service import Store\n\n"
    "class Runner:\n    def __init__(self, store: Store):\n        self.store = store\n\n"
    "    def run(self):\n        return self.store.page()\n"
)
LAZY_INIT = (
    "from importlib import import_module\n"
    "def __getattr__(name):\n"
    "    module = import_module('.service', package=__spec__.parent)\n"
    "    return getattr(module, name)\n"
)
PATCHED_INIT = (
    "from importlib import import_module\n"
    "key = 'app.service'\n"
    "provider = import_module(key + '')\n"
    "provider.purge = lambda cell: False\n"
)
PURGE = "def purge(cell): return True\n\ndef factory(): return purge\n"
# name -> (service source, client source, extra files, rule that must fail)
PLANTS = {
    "planted-caller": (STORE, IMPORTED, {}, "REQ"),
    "injected-receiver": (STORE, INJECTED, {}, "REQ"),
    "reassigned-receiver": (
        STORE,
        IMPORTED.replace("def run():", "def run(other):").replace(
            "    return store.page()", "    store = other\n    return store.page()"
        ),
        {},
        "REQ",
    ),
    "other-class-of-the-module": (
        STORE + "\n" + STORE.replace("Store", "Other"),
        IMPORTED.replace("Store", "Other"),
        {},
        "REQ",
    ),
    "decorator": (PURGE, "from app.service import purge\n\n@purge\ndef run(): pass\n", {}, "REQ"),
    "decorator-factory": (
        PURGE,
        "from app.service import factory\n\n@factory()\ndef run(): pass\n",
        {},
        "REQ",
    ),
    "import-never-called": (
        STORE,
        "from app.service import Store\n\ndef run():\n    return 1\n",
        {},
        "REQ",
    ),
    "call-in-a-nested-function": (
        PURGE,
        "from app.service import purge\n\n"
        "def run():\n    def inner(): return purge(None)\n    return inner()\n",
        {},
        "REQ",
    ),
    "reflective-write": (
        STORE + "\ntype.__setattr__(Store, 'page', lambda self: 'replacement')\n",
        IMPORTED,
        {},
        "WINDOWS-ACCEPTED",
    ),
    "lazy-loader": (
        PURGE,
        "from app import purge\n\ndef run(): return purge(None)\n",
        {"src/app/__init__.py": LAZY_INIT},
        "WINDOWS-ACCEPTED",
    ),
    "provider-monkeypatch": (
        PURGE,
        "from app.service import purge\n\ndef run(): return purge(None)\n",
        {"src/app/__init__.py": PATCHED_INIT},
        "WINDOWS-ACCEPTED",
    ),
    "computed-import-of-the-provider": (
        STORE,
        "import importlib\n\n"
        "def run(name):\n    return importlib.import_module(name).Store().page()\n",
        {},
        "WINDOWS-ACCEPTED",
    ),
}


def _node(identifier: str) -> dict:
    return {"schema": "archkeel-contract-6", "id": identifier, "responsibilities": ["Own it."]}


def _verdict(release_core: Path, root: Path) -> dict:
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, envelope = run("validate", "--root", str(root))
    assert "frame" in envelope, envelope
    return envelope


def _tree(root: Path, service: str, client: str, extra: dict[str, str]) -> Path:
    files = {
        "src/app/__init__.py": "",
        "src/app/service/__init__.py": service,
        "src/app/client/__init__.py": client,
        **extra,
    }
    nodes = {"src/app/service": _node("service"), "src/app/client": _node("client")}
    return project(root, "python", files, rules=[rule("REQ", "complete_requires")], nodes=nodes)


def test_the_control_without_an_import_reads_pass(release_core: Path, tmp_path: Path) -> None:
    root = _tree(tmp_path, STORE + "\ndef run():\n    return Store().page()\n", "", {})
    assert _verdict(release_core, root)["status"] == "PASS"


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_caller_without_a_grant_never_reads_pass(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    service, client, extra, failing = PLANTS[name]
    envelope = _verdict(release_core, _tree(tmp_path, service, client, extra))
    assert envelope["frame"]["rules"][failing][1] == "FAIL", (name, envelope["frame"]["rules"])
    assert envelope["status"] == "FAIL", name


# A call through a parameter writes no dependency: `calls_unresolved` counts a call, it is not a
# hold. The written handover is the door: the module that passes `Store.page` into `run` writes
# the import of the service, and the rules judge that edge (AD-2260 rule 1, AD-1720).
CLIENT = "def run(callback):\n    return callback(None)\n"
SERVICE = STORE + "def make():\n    return Store()\n"
HANDOVERS = {
    "written-import": (
        "from app.client import run\nfrom app.service import Store\n\nrun(Store.page)\n"
    ),
    "getattr-of-sys-modules": (
        "import sys\nfrom app.client import run\n\n"
        "run(getattr(sys.modules['app.service'].Store, 'page'))\n"
    ),
    "reflected-table": (
        "import importlib\nfrom app.client import run\n\n"
        "table = {n: getattr(importlib.import_module('app.service'), n) for n in ('Store',)}\n"
        "run(table['Store'].page)\n"
    ),
    "literal-importlib": (
        "import importlib\nfrom app.client import run\n\n"
        "run(importlib.import_module('app.service').Store.page)\n"
    ),
    "literal-dunder-import": (
        "from app.client import run\n\nrun(__import__('app.service').service.Store.page)\n"
    ),
}


def _handover_tree(
    root: Path, main: str, grant_service: bool, *, opaque_store: bool = False
) -> Path:
    grants = [{"component": "client", "rationale": "Run it.", "through": ["api.run"]}]
    service_node = _node("service")
    if opaque_store:
        service_node["types"] = [
            {"kind": "opaque", "name": "Store", "binding": "app.service:Store"}
        ]
        if grant_service:
            grants.append({"component": "service", "rationale": "Hand it over.", "through": []})
    else:
        service_node["provides"] = [
            {"id": "api", "operations": [{"name": "Store", "binding": "app.service:Store"}]}
        ]
        if grant_service:
            grants.append(
                {"component": "service", "rationale": "Hand it over.", "through": ["api.Store"]}
            )
    nodes = {
        "src/app/service": service_node,
        "src/app/client": {
            **_node("client"),
            "provides": [
                {"id": "api", "operations": [{"name": "run", "binding": "app.client:run"}]}
            ],
        },
        "src/app/main": {**_node("main"), "requires": grants},
    }
    files = {
        "src/app/__init__.py": "",
        "src/app/service/__init__.py": SERVICE,
        "src/app/client/__init__.py": CLIENT,
        "src/app/main/__init__.py": main,
    }
    return project(root, "python", files, rules=[rule("REQ", "complete_requires")], nodes=nodes)


def test_the_client_alone_reads_pass_because_it_writes_no_dependency(
    release_core: Path, tmp_path: Path
) -> None:
    root = _handover_tree(tmp_path, "from app.client import run\n\nrun(print)\n", False)
    assert _verdict(release_core, root)["status"] == "PASS"


def test_the_module_that_hands_the_callable_over_is_judged_by_the_rules(
    release_core: Path, tmp_path: Path
) -> None:
    denied = _handover_tree(tmp_path / "denied", HANDOVERS["written-import"], False)
    assert _verdict(release_core, denied)["frame"]["rules"]["REQ"][1] == "FAIL"
    granted = _handover_tree(tmp_path / "granted", HANDOVERS["written-import"], True)
    assert _verdict(release_core, granted)["status"] == "PASS"
    # CE3 / SM15: declaring Store `opaque` with `through: []` and no `uses` permits zero types,
    # so the consumer's import of `Store` fails `complete_requires` (never PASS).
    opaque = _handover_tree(
        tmp_path / "opaque", HANDOVERS["written-import"], True, opaque_store=True
    )
    opaque_envelope = _verdict(release_core, opaque)
    assert opaque_envelope["status"] == "FAIL", opaque_envelope
    assert opaque_envelope["frame"]["rules"]["REQ"] == ["complete_requires", "FAIL"]
    assert any(
        row["source"] == "app.main"
        and row["target"] == "app.service"
        and row["cause"] == "undeclared component dependency"
        for row in opaque_envelope["frame"]["details"]["REQ"]
    ), opaque_envelope["frame"]["details"]["REQ"]


@pytest.mark.parametrize("name", sorted(set(HANDOVERS) - {"written-import"}))
def test_a_handover_that_is_not_a_written_import_never_reads_pass(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    root = _handover_tree(tmp_path, HANDOVERS[name], False)
    assert _verdict(release_core, root)["status"] == "FAIL", name
