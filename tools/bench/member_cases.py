# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The member accesses that gave a wrong verdict before, as small projects for rule_test.py.

The type `Vault` is opaque, and the member `run` of `Plan` is planned.
"""

import json
import tempfile
from pathlib import Path

# The code of `Vault`, the code that reads it and the correct verdict.
CALLABLE = "from typing import Callable\nclass Vault{}:\n    open: Callable[[], int]\n"
OWN = "class Own:\n    def open(self): return 2\ndef show(v: Own | Vault): return v.open()\n"
CHILD = "from threading import Thread\nclass Child({}): pass\ndef show(v: Child): return v.name\n"
NAMED = "class Vault:\n    name: str = ''\n"
SETTER = """class Vault:
    @property
    def size(self): return 1
    @size.setter
    def size(self, value): pass
"""
PLAN = "class Vault: pass\nclass Plan:\n    @property\n    def run(self): return print\n"
READ = "from app.store.vault import Plan\nclass Own:\n    def run(self): return 2\n"
READ += "def show(v: {}): return v.run()\n"
MEMBERS = {
    "a field with a function beside a method": (CALLABLE.format(""), OWN, "FAIL"),
    "a field with a function and a library base": (
        CALLABLE.format("(Exception)"),
        "def show(v: Vault): return v.open()\n",
        "FAIL",
    ),
    "a library class before the opaque class": (NAMED, CHILD.format("Thread, Vault"), "PASS"),
    "a library class after the opaque class": (NAMED, CHILD.format("Vault, Thread"), "FAIL"),
    "a property with a setter": (SETTER, "def show(v: Vault): return v.size\n", "FAIL"),
    # `Plan` is not opaque. Only its planned member `run` is forbidden.
    "a planned property": (PLAN, READ.format("Plan"), "FAIL"),
    "a planned property beside a method": (PLAN, READ.format("Own | Plan"), "FAIL"),
}
WRITES = {
    f"opaque field: {statement}": (
        "class Vault:\n    code: int = 0\n",
        f"def use(vault: Vault):\n    {statement}\n",
        "FAIL",
    )
    for statement in ("vault.code = 9", "vault.code += 1", "del vault.code")
}
REEXPORTS = {
    f"facade field: {name}": (
        "class Vault:\n    count: int = 0\n    price: int = 0\n",
        f"def use(vault: Vault):\n    return vault.{name}\n",
        verdict,
    )
    for name, verdict in (("count", "PASS"), ("price", "FAIL"))
}
MODULE_WRITE = "direct module write"


def check_members(core, counts, environment, run):
    """Scan each case of MEMBERS. The component `page` has no grant for a member of `Vault`."""
    wrong = 0
    cases = {**MEMBERS, **WRITES, **REEXPORTS, MODULE_WRITE: ("", "", "FAIL")}
    for name, (vault, view, expected) in cases.items():
        with tempfile.TemporaryDirectory(prefix="rule-test-member-") as directory:
            root = Path(directory).resolve() / "project"
            opaque = {"kind": "opaque", "name": "Vault", "binding": "app.store.vault:Vault"}
            requires = {"component": "store", "modules": ["app.store.vault"], "through": []}
            requires |= {"decided_by": "architect", "rationale": "Read the vault."}
            rule = {"id": "REQUIRES", "kind": "complete_requires", "decided_by": "architect"}
            rule |= {"provenance": ["reference.md"], "rationale": "Check the member accesses."}
            plan = {"name": "run", "binding": "app.store.vault.Plan:run", "lifecycle": "planned"}
            nodes = {
                ".": {"id": "app", "rules": [rule]},
                "app/store": {"id": "store", "modules": ["app.store.vault"], "types": [opaque]},
                "app/page": {"id": "page", "requires": [requires]},
            }
            nodes["app/store"]["provides"] = [{"id": "plan", "operations": [plan]}]
            entry = "app.store.vault"
            files = {"app/store/vault.py": vault, "reference.md": ""}
            checked = "REQUIRES"
            if name in REEXPORTS:
                record = {
                    **opaque,
                    "kind": "record",
                    "fields": [{"name": field, "type": "integer"} for field in ("count", "price")],
                }
                nodes["app/store"]["types"] = [record]
                entry = "app.facade"
                files["app/facade/__init__.py"] = "from app.store.vault import Vault\n"
                nodes["app/facade"] = {
                    "id": "facade",
                    "types": [{**record, "binding": "app.facade:Vault"}],
                    "requires": [{**requires, "types": ["Vault"]}],
                }
                nodes["app/page"]["requires"] = [
                    {
                        "component": "facade",
                        "through": [],
                        "decided_by": "architect",
                        "rationale": "Read the public field.",
                        "uses": [{"type": "Vault", "members": ["count"]}],
                    }
                ]
            files["app/page/view.py"] = f"from {entry} import Vault\n{view}"
            if name == MODULE_WRITE:
                checked = "INTERFACE"
                nodes["."]["rules"].append({**rule, "id": checked, "kind": "interface_boundary"})
                nodes["app/store"] = {"id": "store"}
                operation = {"name": "ok", "binding": "app.facade:ok"}
                nodes["app/facade"] = {
                    "id": "facade",
                    "provides": [{"id": "api", "operations": [operation]}],
                }
                nodes["app/page"]["requires"] = [
                    {
                        "component": "facade",
                        "through": ["api.ok"],
                        "decided_by": "architect",
                        "rationale": "Use the published operation.",
                    }
                ]
                files["app/facade/__init__.py"] = "def run(): pass\ndef ok(): pass\n"
                files["app/page/view.py"] = "import app.facade as facade\nfacade.run = print\n"
            files |= dict.fromkeys(("app/__init__.py", "app/store/__init__.py"), "")
            files["app/page/__init__.py"] = ""
            files["archkeel.toml"] = '[scan]\nlanguage = "python"\nroots = ["app"]\n'
            files["archkeel.toml"] += 'namespace = "app"\npython = "3.13"\n'
            for place, node in nodes.items():
                node |= {"schema": "archkeel-contract-6", "responsibilities": ["Hold the case."]}
                files[f"{place}/.archkeel.json"] = json.dumps(node)
            for place, text in files.items():
                (root / place).parent.mkdir(parents=True, exist_ok=True)
                (root / place).write_text(text)
            env = environment(Path(directory))
            run(["git", "init", "-q"], root, env)
            run(["git", "add", "-A"], root, env)
            author = ["-c", "user.name=rule-test", "-c", "user.email=rule-test@example.invalid"]
            run(["git", *author, "commit", "-q", "-m", "Case"], root, env)
            request = dict(protocol="archkeel-core-scan-2", mode="verification", root=str(root))
            reply = run([core, "scan"], root, env, exits=(0, 3), input=json.dumps(request))
        _, status = json.loads(reply)["frame"]["rules"][checked]
        counts["direct", "member", status] += 1
        if status != expected and (name not in MEMBERS or status != "UNKNOWN"):
            print(f"Wrong {status} (direct, member): {name} (expected {expected})")
            wrong += 1
    return wrong
