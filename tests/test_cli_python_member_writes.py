# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written member uses must follow the grant of the defining type."""

import json
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_python_member_sites import requires
from test_cli_unread_members import OPAQUE, READ, RECORD, RULES, VAULT, command, grant, python

WRITES = [
    "vault.code = 9",
    "vault.code: int = 9",
    "vault.code += 1",
    "del vault.code",
    "vault.code, spare = 9, 0",
    "for vault.code in [9]:\n        pass",
    "with nullcontext(9) as vault.code:\n        pass",
]


@pytest.mark.parametrize("write", WRITES)
@pytest.mark.parametrize("granted", [False, True])
def test_a_write_to_an_opaque_field_is_no_pass(
    release_core: Path, tmp_path: Path, write: str, granted: bool
) -> None:
    source = "from contextlib import nullcontext\n" + READ.replace("-> int", "-> None")
    source = source.replace("return vault.code", write)
    rights = {"uses": [{"type": "Vault", "members": ["code"]}]} if granted else {}
    page = grant("store", "app.store.vault", **rights)
    store = {"types": [RECORD]} if granted else OPAQUE
    verdict, denied, held = requires(release_core, tmp_path, False, source, page=page, store=store)
    if granted:
        assert (verdict, denied, held) == ("PASS", [], [])
    else:
        assert (verdict, denied, held) == (
            "FAIL",
            [("app.store.vault:opaque:Vault.code", "src/app/page/view.py:6")],
            [],
        )


def test_a_write_in_the_own_component_passes(release_core: Path, tmp_path: Path) -> None:
    store = f"{VAULT}\ndef change(vault: Vault):\n    vault.code = 9\n"
    result = python(
        release_core,
        tmp_path,
        "watch",
        read="",
        more={"src/app/store/vault.py": store},
    )
    assert result[0] == "PASS", result


def test_a_bare_attribute_annotation_is_not_a_write(release_core: Path, tmp_path: Path) -> None:
    source = READ.replace("-> int", "-> None").replace("return vault.code", "vault.code: int")
    assert python(release_core, tmp_path, "watch", read=source)[0] == "PASS"


@pytest.mark.parametrize(
    ("annotation", "granted", "expected"),
    [
        ("Child", (), "FAIL"),
        ("Child", ("Vault",), "PASS"),
        ("Vault | Other", ("Other",), "UNKNOWN"),
        ("Vault | Other", ("Vault",), "UNKNOWN"),
        ("Vault | Other", ("Other", "Vault"), "PASS"),
        ("", (), "UNKNOWN"),
    ],
)
def test_a_write_uses_each_defining_class(
    release_core: Path, tmp_path: Path, annotation: str, granted: tuple[str, ...], expected: str
) -> None:
    store = f"{VAULT}\nclass Child(Vault): pass\n\nclass Other:\n    code: int = 0\n"
    records = [RECORD, {**RECORD, "name": "Other", "binding": "app.store.vault:Other"}]
    opaque = [
        *OPAQUE["types"],
        {"kind": "opaque", "name": "Other", "binding": "app.store.vault:Other"},
    ]
    receiver = f"vault: {annotation}" if annotation else "vault"
    source = (
        "from app.store.vault import Child, Other, Vault\n\n"
        f"def change({receiver}):\n    vault.code = 9\n"
    )
    rights = {"uses": [{"type": cls, "members": ["code"]} for cls in granted]} if granted else {}
    page = grant("store", "app.store.vault", **rights)
    result = python(
        release_core,
        tmp_path,
        "watch",
        read=source,
        page=page,
        store={"types": records if granted else opaque},
        more={"src/app/store/vault.py": store},
    )
    assert result[0] == expected, result


@pytest.mark.parametrize(
    ("route", "member", "expected"),
    [
        (route, member, expected)
        for route in ("direct", "same-component", "facade", "two-files", "own-type")
        for member, expected in (("count", "PASS"), ("price", "FAIL"))
    ]
    + [("untyped", "price", "UNKNOWN"), ("ambiguous", "price", "UNKNOWN")],
)
def test_a_reexport_preserves_the_member_grant(
    release_core: Path, tmp_path: Path, route: str, member: str, expected: str
) -> None:
    definition = "class Order:\n    count: int = 0\n    price: int = 0\n"
    owner = "model"
    module = "app.model.types"
    facade_file = "src/app/facade/__init__.py"
    record = {
        **RECORD,
        "name": "Order",
        "binding": "app.model.types:Order",
        "fields": [{"name": name, "type": "integer"} for name in ("count", "price")],
    }
    files = {f"src/app/{name}__init__.py": "" for name in ("", "client/", "facade/", "model/")}
    files["src/app/model/types.py"] = definition
    nodes = {"src/app/model": node("model", modules=[module], types=[record])}
    if route == "same-component":
        module = "app.model.door"
        files["src/app/model/door.py"] = "from .types import Order\n__all__ = ['Order']\n"
        nodes["src/app/model"] = node(
            "model",
            modules=["app.model.types", module],
            types=[{**record, "binding": f"{module}:Order"}],
        )
    elif route != "direct":
        owner, module = "facade", "app.facade"
        files[facade_file] = "from app.model.types import Order as Order\n"
        if route == "two-files":
            files["src/app/facade/door.py"] = files[facade_file] + "__all__ = ['Order']\n"
            files[facade_file] = "from .door import Order as Order\n"
        if route == "own-type":
            files[facade_file] = definition
        needs = [] if route == "own-type" else [grant("model", "app.model.types", types=["Order"])]
        nodes["src/app/facade"] = node(
            "facade",
            requires=needs,
            types=[{**record, "binding": f"{module}:Order"}],
        )
    rights = grant(owner, module, uses=[{"type": "Order", "members": ["count"]}])
    rights.pop("modules")
    imports = f"from {module} import Order\n"
    if route == "ambiguous":
        files[facade_file] += "from app.model.types import Order as OtherOrder\n"
        nodes["src/app/facade"]["types"].append(
            {
                **record,
                "name": "OtherOrder",
                "binding": f"{module}:OtherOrder",
            }
        )
        rights["uses"].append({"type": "OtherOrder", "members": ["price"]})
        imports += f"from {module} import OtherOrder\n"
    nodes["src/app/client"] = node("client", requires=[rights])
    annotation = "" if route == "untyped" else ": Order"
    files["src/app/client/view.py"] = (
        f"{imports}\ndef show(order{annotation}) -> int:\n    return order.{member}\n"
    )
    project(tmp_path, "python", files, rules=RULES, nodes=nodes)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    if expected == "FAIL":
        (finding,) = (row for row in frame["verification"]["findings"] if row["rule"] == "REQUIRES")
        assert finding["locations"][0]["path"] == "src/app/client/view.py"
        assert finding["locations"][0]["line"] == 4
        assert finding["requires_cause"]["member"] == "price"
    elif expected == "PASS":
        assert any(
            row["verdict"] == "covered"
            and row["observed_binding"].endswith(":Order.count")
            and row["contract_declaration"] == f"component:client#requires.{owner}"
            for row in frame["verification"]["access_conformance"]["items"]
            if row["observed_binding"]
        )


@pytest.mark.parametrize("granted", [False, True])
def test_a_direct_write_to_a_module_uses_its_member(
    release_core: Path, tmp_path: Path, granted: bool
) -> None:
    files = {
        "src/app/__init__.py": "",
        "src/app/facade/__init__.py": "def run(): pass\ndef ok(): pass\n",
        "src/app/client/__init__.py": "import app.facade as facade\nfacade.run = print\n",
    }
    operation = "run" if granted else "ok"
    binding = {"name": operation, "binding": f"app.facade:{operation}"}
    ports = [{"id": "api", "operations": [binding]}]
    rights = grant("facade", "app.facade", through=[f"api.{operation}"])
    if not granted:
        rights.pop("modules")
    modules = {"modules": ["app.facade"]} if granted else {}
    nodes = {
        "src/app/facade": node("facade", provides=ports, **modules),
        "src/app/client": node("client", requires=[rights]),
    }
    rules = [*RULES, rule("INTERFACE", "interface_boundary")]
    project(tmp_path, "python", files, rules=rules, nodes=nodes)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["REQUIRES"][1] == ("PASS" if granted else "FAIL"), frame["explained"]
    assert frame["rules"]["INTERFACE"][1] == ("PASS" if granted else "FAIL"), frame["explained"]
    if not granted:
        assert any(
            row["rule"] == "REQUIRES"
            and row["observed_binding"] == "app.facade:run"
            and row["locations"][0]["line"] == 2
            for row in frame["verification"]["findings"]
        )
