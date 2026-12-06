"""Positive and negative controls on the product: tiny Python projects in a scratch directory, run through the real CLI and core.
usage: python3 controls.py <repo root with the prebuilt core and the venv> <scratch dir>"""
import copy, json, pathlib, subprocess, sys, shutil

REPO = pathlib.Path(sys.argv[1])
SCR = pathlib.Path(sys.argv[2])
flat = json.load(open(REPO / "native/architecture-contract.json"))
HEAD = {"rationale": "Control.", "provenance": ["README.md"], "decided_by": "architect"}


def contract(grant_through=None, grant=True, rules=("complete_requires", "interface_boundary", "forbidden")):
    app = {"id": "COMP-APP", "label": "app", "packages": ["shop.app"], "exact_modules": ["shop"], "responsibilities": ["Use the library."], "forbidden_responsibilities": [],
           "provenance": ["README.md"], "decided_by": "architect",
           "requires": ([{"component": "lib", "rationale": "Use the library."} | ({"through": grant_through} if grant_through else {})] if grant else [])}
    lib = {"id": "COMP-LIB", "label": "lib", "packages": ["shop.lib"], "public": ["shop.lib.api"], "responsibilities": ["Offer the api."],
           "forbidden_responsibilities": [], "provenance": ["README.md"], "decided_by": "architect", "requires": []}
    r = []
    if "complete_requires" in rules:
        r.append({"id": "REQ", "kind": "complete_requires", **HEAD})
    if "interface_boundary" in rules:
        r.append({"id": "IFACE", "kind": "interface_boundary", **HEAD})
    if "forbidden" in rules:
        r.append({"id": "NOPRIV", "kind": "forbidden_dependency", "source": "shop.app", "target": "shop.lib._internal", "include_type_checking": True, **HEAD})
    return {"$schema": flat["$schema"], "schema_version": flat["schema_version"] + ".0" if flat["schema_version"].count(".") == 1 else flat["schema_version"],
            "components": [app, lib], "declarations": {}, "rules": r}


def project(name, imports, **kw):
    d = SCR / name
    if d.exists():
        shutil.rmtree(d)
    for p in ("shop/app", "shop/lib"):
        (d / p).mkdir(parents=True)
        (d / p / "__init__.py").write_text("")
    (d / "shop/__init__.py").write_text("")
    (d / "shop/lib/api.py").write_text("def public():\n    return 1\n")
    (d / "shop/lib/_internal.py").write_text("def secret():\n    return 2\n")
    (d / "shop/app/main.py").write_text(imports)
    (d / "README.md").write_text("control\n\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n    app --> lib\n```\n")
    (d / "pyproject.toml").write_text('[project]\nname = "ctl"\nversion = "0"\nrequires-python = ">=3.11"\n')
    (d / "archkeel.toml").write_text('[scan]\nroots = ["shop"]\nnamespace = "shop"\ncontract = "architecture-contract.json"\n')
    (d / "architecture-contract.json").write_text(json.dumps(contract(**kw), indent=1))
    subprocess.run("git init -q . && git add -A && git -c user.email=a@b -c user.name=x commit -qm i", shell=True, cwd=d, check=True)
    return d


def run(d):
    out = subprocess.run(["uv", "run", "--locked", "archkeel", "validate", "--config", str(d / "archkeel.toml"), "--json"], cwd=REPO, capture_output=True, text=True)
    try:
        return json.loads(out.stdout), out.returncode, out.stderr[-300:]
    except Exception:
        return None, out.returncode, (out.stdout + out.stderr)[-500:]


if __name__ == "__main__":
    scen = {
        "pass-public-import": ("from shop.lib.api import public\n", {}),
        "fail-private-import-all-rules": ("from shop.lib._internal import secret\n", {}),
        "private-import-grant-without-through": ("from shop.lib._internal import secret\n", {"rules": ("complete_requires", "interface_boundary")}),
        "private-import-only-complete-requires": ("from shop.lib._internal import secret\n", {"rules": ("complete_requires",)}),
        "no-grant-public-import": ("from shop.lib.api import public\n", {"grant": False}),
    }
    for name, (src, kw) in scen.items():
        d = project(name, src, **kw)
        data, code, err = run(d)
        print(name, code, json.dumps(data)[:0] if data else err)
        json.dump(data, open(SCR / f"{name}.json", "w"), indent=1)
