# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written interface imports decide independently of the effects of an escaped namespace."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from contract_projects import project as contract_project
from contract_tree import node
from core_support import EMPTY_GRAPH
from corpus_support import commit_tree
from test_cli_native_python_imports import RULE, verdict
from test_cli_python_writer_sites import _approve

HOLD = 'import importlib.resources\nimportlib.resources.files("app")\n'
SERVICE = "def run() -> None:\n    pass\n"
UNUSED = "app.other:unused"
OTHER = "def unused() -> None:\n    pass\n\n\ndef helper() -> None:\n    pass\n"


def provided(entries: list[str]) -> dict[str, Any]:
    """The fields of a node that publishes the entries: `module:name` is an operation.

    The operation takes the name of its module and its item, so two modules can publish one name.
    """
    operations = [
        {
            "name": f"{entry.split(':')[0].rsplit('.', 1)[-1]}_{entry.split(':')[1]}",
            "binding": entry,
        }
        for entry in entries
        if ":" in entry
    ]
    modules = [entry for entry in entries if ":" not in entry]
    return {
        **({"provides": [{"id": "api", "operations": operations}]} if operations else {}),
        **({"modules": modules} if modules else {}),
    }


def grant(component: str, entries: list[str]) -> dict[str, Any]:
    """The grant of a consumer for the entries that `provided` publishes."""
    fields = provided(entries)
    operations = fields.get("provides", [{"operations": []}])[0]["operations"]
    return {
        "component": component,
        "rationale": "Use it.",
        "through": [f"api.{operation['name']}" for operation in operations],
        **({"modules": fields["modules"]} if "modules" in fields else {}),
    }


def write_tree(
    root: Path,
    files: dict[str, str],
    rules: list[dict[str, Any]],
    public: list[str],
    *,
    facade_in_service: bool = True,
) -> Path:
    """The component `service` owns `src/app`; `client` (and an own `facade`) are nested nodes."""
    nodes = {"src/app": node("service", **provided(public))}
    uses = "service" if facade_in_service else "facade"
    if not facade_in_service:
        nodes["src/app/facade"] = node(
            "facade", requires=[grant("service", public)], **provided(["app.facade:run"])
        )
    entries = public if facade_in_service else ["app.facade:run"]
    nodes["src/app/client"] = node("client", requires=[grant(uses, entries)])
    return contract_project(root, "python", {"p": EMPTY_GRAPH, **files}, rules=rules, nodes=nodes)


def tree(
    root: Path,
    *,
    facade_in_service: bool,
    script: str | None,
    public: list[str],
    facade: str = "from app.service import run\n",
    client: str = "from app.facade import run\n\nrun()\n",
) -> Path:
    """`client` calls `run` through `app.facade`, which re-exports it from `app.service`."""
    files = {
        "src/app/__init__.py": "",
        "src/app/service.py": SERVICE,
        "src/app/other.py": OTHER,
        "src/app/facade/__init__.py": facade,
        "src/app/client/__init__.py": client,
        **({"scripts/tool.py": script} if script else {}),
    }
    rules = [
        {**RULE, "id": "INTERFACE", "kind": "interface_boundary", "include_type_checking": True}
    ]
    return write_tree(root, files, rules, public, facade_in_service=facade_in_service)


def place(frame: dict[str, Any], evidence: str) -> tuple[str, int]:
    found = frame["locations"][evidence]
    return found["path"], found["line"]


def actions(result: dict[str, Any], entry: str) -> list[str | None]:
    """The action word of the `usage_unknown` gap of one public entry (the frame states it)."""
    gaps = result["frame"]["gaps"]
    return [
        g.get("action")
        for g in gaps
        if g["kind"] == "interface.usage_unknown" and g["subject"].endswith(entry)
    ]


def holds(result: dict[str, Any]) -> dict[str, str]:
    """The text of each `usage_unknown` gap, by public entry."""
    rows = result["frame"]["unsupported"]["rules"]
    return {
        name.rsplit(":", 2)[-2] + ":" + name.rsplit(":", 1)[-1]: text
        for name, text in rows.items()
        if name.startswith("hygiene:interface.usage_unknown:")
    }


def test_an_outside_writer_keeps_the_window_and_the_written_facade_passes(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script="import app.facade as facade\nfacade.run = print\n",
        public=["app.service:run", "app.facade:run"],
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        window["file"] == "scripts/tool.py" for window in frame["windows"]["WINDOWS-ACCEPTED"]
    )


@pytest.mark.parametrize("forbidden", [False, True])
def test_an_outside_window_does_not_decide_a_written_interface(
    release_core: Path, tmp_path: Path, forbidden: bool
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script="import app.facade as facade\nfacade.run = print\n",
        public=["app.service:run"] + ([] if forbidden else ["app.facade:run"]),
    )
    expected = "FAIL" if forbidden else "PASS"
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == expected
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert frame["rule_windows"]["INTERFACE"]["ids"] == [window["id"]]
    _approve(root, window)
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == expected
    # The contract proves no human review, so the core rejects the approval: the window stays FAIL.
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    [rejected] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert rejected["id"] == window["id"]
    assert rejected["rejected_approvals"][0]["reason"] == "human_authorization_missing"


def test_missing_written_binding_stays_unknown_beside_an_outside_window(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script="import app.facade as facade\nfacade.run = print\n",
        public=["app.facade"],
        facade="def run(): pass\nothers = []\n__all__ = ['run'] + others\n",
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert frame["rule_windows"]["INTERFACE"]["ids"]
    assert frame["rule_holds"]["INTERFACE"]


def test_a_written_facade_import_passes_when_the_namespace_later_escapes(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script=None,
        public=["app.service:run", "app.facade"],
        facade="from app.service import run\n__all__ = ['run']\n",
        client=(
            "from app.facade import run\nimport app.facade as facade\n"
            "saved = facade\nsaved_again = facade\n"
        ),
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]
    escapes = [
        window
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        if window["cause"].startswith("escaped_value:")
    ]
    assert ("src/app/client/__init__.py", 3) in [
        place(frame, evidence) for escape in escapes for evidence in escape["evidence"]
    ]


@pytest.mark.parametrize(
    ("facade", "binding", "covers_other"),
    [
        ("import app.service\n", "app", True),
        ("import app.service as service\n", "service", False),
    ],
)
def test_an_escaped_reexport_keeps_the_bound_package_window(
    release_core: Path, tmp_path: Path, facade: str, binding: str, covers_other: bool
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script=None,
        public=["app.facade"],
        facade=facade,
        client=f"from app.facade import {binding} as ns\nsaved = ns\n",
    )
    (root / "src/app/other").mkdir()
    (root / "src/app/other.py").rename(root / "src/app/other/__init__.py")
    (root / "src/app/other/.archkeel.json").write_text(json.dumps(node("other")))
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["rules"].append(
        {
            **RULE,
            "id": "OTHER-CONSTRUCT",
            "kind": "forbidden_construct",
            "source": "app.other",
            "constructs": ["getattr"],
            "allowed_sources": [],
            "exact_sources": [],
        }
    )
    path.write_text(json.dumps(contract))
    commit_tree(root)
    frame = verdict(release_core, root)["frame"]
    linked = frame.get("rule_windows", {}).get("OTHER-CONSTRUCT", {}).get("ids", [])
    escape_ids = [
        window["id"]
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        if window["cause"].startswith("escaped_name:")
        and ("src/app/client/__init__.py", 2)
        in [place(frame, evidence) for evidence in window["evidence"]]
    ]
    assert escape_ids, (frame["windows"], frame["locations"])
    assert bool(set(linked) & set(escape_ids)) == covers_other, frame


def test_a_published_reexport_under_type_checking_passes(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script=None,
        public=["app.facade:run"],
        client=(
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.facade import run\n"
        ),
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]


def test_a_later_public_hop_cannot_grant_an_unpublished_written_entry(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(tmp_path, facade_in_service=True, script=None, public=["app.service:run"])
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    violation = frame["details"]["INTERFACE"][0]
    assert violation["target"] == "app.facade:run"
    assert place(frame, violation["evidence"][0]) == ("src/app/client/__init__.py", 1)


def test_a_written_import_from_unpublished_io_contracts_fails(
    release_core: Path, tmp_path: Path
) -> None:
    root = write_tree(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/service.py": "VALUE = 1\n",
            "src/app/client/__init__.py": "from app.engine.io.contracts import OPTIONAL_TYPE\n",
            "src/app/engine/io/contracts.py": "OPTIONAL_TYPE = 1\n",
        },
        [{**RULE, "id": "INTERFACE", "kind": "interface_boundary"}],
        ["app.service:VALUE"],
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
    violation = frame["details"]["INTERFACE"][0]
    assert violation["target"] == "app.engine.io.contracts:OPTIONAL_TYPE"
    assert place(frame, violation["evidence"][0]) == ("src/app/client/__init__.py", 1)


@pytest.mark.parametrize(
    ("facade", "public", "expected"),
    [
        ("def run(): pass\n__all__ = ['other']\n", ["app.facade"], "FAIL"),
        ("def run(): pass\n", ["app.facade"], "PASS"),
        ("def run(): pass\nothers = []\n__all__ = ['run'] + others\n", ["app.facade"], "UNKNOWN"),
        ("def other(): pass\n__all__ = ['run']\n", ["app.facade:run"], "UNKNOWN"),
        ("def run(): pass\nrun = 1\n", ["app.facade:run"], "UNKNOWN"),
    ],
)
def test_a_written_name_follows_the_module_publication(
    release_core: Path, tmp_path: Path, facade: str, public: list[str], expected: str
) -> None:
    root = tree(tmp_path, facade_in_service=True, script=None, public=public, facade=facade)
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == expected, frame


def test_a_package_attribute_that_can_be_a_submodule_stays_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(tmp_path, facade_in_service=True, script=None, public=["app.facade:run"])
    (root / "src/app/facade/run.py").write_text("VALUE = 1\n")
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN", frame


@pytest.mark.parametrize("facade_in_service", [False, True], ids=["own-facade", "same-component"])
def test_a_proven_route_has_no_hold(
    release_core: Path, tmp_path: Path, facade_in_service: bool
) -> None:
    public = ["app.service:run", "app.facade:run"] if facade_in_service else ["app.service:run"]
    root = tree(tmp_path, facade_in_service=facade_in_service, script=None, public=public)
    result = verdict(release_core, root)
    assert holds(result) == {}, result["frame"]["unsupported"]["rules"]
    assert result["frame"]["rules"]["INTERFACE"][1] == "PASS", result["frame"]["details"]


def test_an_entry_that_no_import_names_is_still_removable(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(tmp_path, facade_in_service=False, script=None, public=["app.service:run", UNUSED])
    result = verdict(release_core, root)
    found = holds(result)
    assert list(found) == [UNUSED], found
    assert "Remove the entry from `public`" in found[UNUSED], found
    assert actions(result, UNUSED) == ["no_import_found"]


def test_an_outside_window_does_not_hide_an_unused_entry(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(tmp_path, facade_in_service=False, script=HOLD, public=["app.service:run", UNUSED])
    found = holds(verdict(release_core, root))
    assert "app.service:run" not in found
    assert "Remove the entry from `public`" in found[UNUSED], found


# #2203: the facade gives the entry another name (`run as public_run`).
ALIAS = {
    "facade": "from app.service import run as public_run\n",
    "client": "from app.facade import public_run\n\npublic_run()\n",
}


def test_an_outside_script_does_not_hide_a_renamed_written_entry(
    release_core: Path, tmp_path: Path
) -> None:
    entries = ["app.service:run", "app.facade:public_run"]
    root = tree(tmp_path, facade_in_service=True, script=HOLD, public=entries, **ALIAS)
    result = verdict(release_core, root)
    assert result["frame"]["rules"]["INTERFACE"][1] == "PASS"
    assert "writes no binding" in result["frame"]["premise"]
    assert holds(result) == {}


def test_a_proven_route_through_a_renamed_re_export_has_no_hold(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script=None,
        public=["app.service:run", "app.facade:public_run"],
        **ALIAS,
    )
    result = verdict(release_core, root)
    assert holds(result) == {}, result["frame"]["unsupported"]["rules"]
    assert result["frame"]["rules"]["INTERFACE"][1] == "PASS", result["frame"]["details"]


def test_an_unused_entry_stays_removable_beside_a_renamed_route(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(
        tmp_path,
        facade_in_service=True,
        script=HOLD,
        public=["app.service:run", UNUSED],
        **ALIAS,
    )
    found = holds(verdict(release_core, root))
    assert "app.service:run" not in found, found
    assert "Remove the entry from `public`" in found[UNUSED], found


def test_a_rename_of_an_unrelated_name_does_not_hide_an_unused_entry(
    release_core: Path, tmp_path: Path
) -> None:
    """The facade renames `helper`; nothing names `run`, so `run` stays removable."""
    root = tree(
        tmp_path,
        facade_in_service=True,
        script=HOLD,
        public=["app.service:run"],
        facade="from app.other import helper as renamed\n",
        client="from app.facade import renamed\n\nrenamed()\n",
    )
    found = holds(verdict(release_core, root))
    assert "Remove the entry from `public`" in found["app.service:run"], found
