# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An unresolved written site holds rules that need the Rust inventory."""

import json
from pathlib import Path

import pytest
from contract_projects import approve
from corpus_support import commit_tree
from rust_repository import APP, BASE, CRATE_RULES, WORKSPACE, component, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev
GAP = "pub fn invoke(callback: impl FnOnce()) { callback(); }\n"


@pytest.mark.parametrize(
    ("use_name", "gap", "expected"),
    [
        (True, False, "PASS"),
        (False, False, "FAIL"),
        (True, True, "PASS"),
        (False, True, "FAIL"),
    ],
)
def test_unused_public_requires_coverage_of_written_users(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    use_name: bool,
    gap: bool,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": ("pub fn run() { base_crate::make(); }\n" if use_name else "")
            + (GAP if gap else ""),
        },
        rules=(rule("USERS", "unused_public", source="native.base_crate"),),
    )
    commit_tree(root)

    result = validate(root)
    assert "frame" in result, result
    frame = result["frame"]
    assert frame["rules"]["USERS"][1] == expected, frame["rules"]
    if gap:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
        assert frame["window_inventory"]["WINDOWS-ACCEPTED"] == {"complete": True, "count": 1}


@pytest.mark.parametrize(
    ("write_edge", "gap", "expected"),
    [
        (True, False, "PASS"),
        (False, False, "FAIL"),
        (True, True, "UNKNOWN"),
        (False, True, "UNKNOWN"),
    ],
)
def test_uml_imports_require_coverage_of_the_source(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    write_edge: bool,
    gap: bool,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": (
                "pub fn run() { base_crate::make(); }\n" if write_edge else ""
            )
            + (GAP if gap else ""),
        },
        rules=(CRATE_RULES[0],),
    )
    _declare_import(root)
    frame = validate(root)["frame"]
    [verdict] = [row[1] for key, row in frame["rules"].items() if key.startswith("UML-TARGET-")]
    assert verdict == expected, frame["explained"]


def _declare_import(root: Path) -> None:
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract.setdefault("declarations", {})["uml"] = {
        "schema_version": "1.1.0",
        "entities": [
            {
                "id": name,
                "kind": "module",
                "qualified_name": qualified,
                "language": "rust",
                "presence": "planned",
                "provenance": ["docs/target.md"],
                "responsibilities": ["Own this module."],
            }
            for name, qualified in (
                ("app-module", "native.app"),
                ("base-module", "native.base_crate"),
            )
        ],
        "relationships": [
            {
                "id": "app-imports-base",
                "kind": "imports",
                "source_id": "app-module",
                "target_id": "base-module",
                "provenance": ["docs/target.md"],
            }
        ],
        "scopes": [],
    }
    path.write_text(json.dumps(contract))
    commit_tree(root)


@pytest.mark.parametrize("mixed", [False, True], ids=["window", "mixed-configurations"])
def test_one_callable_site_scopes_written_coverage_and_runtime_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, mixed: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    base = component("base", "base_crate")
    base["public"] = ["native.base_crate:make"]
    base["layer"] = "inner"
    app = component("app", "app", ("base",))
    app["layer"] = "outer"
    spare = component("spare", "spare")
    spare["layer"] = "inner"
    rules = (
        *CRATE_RULES,
        rule("INTERFACE", "interface_boundary"),
        rule(
            "NO-SPARE",
            "forbidden_dependency",
            source="native.app",
            target="native.spare",
            include_type_checking=True,
        ),
        rule("LAYERS", "layer_order", layers=["inner", "outer"], components=["app"]),
        rule("SIBLINGS", "sibling_isolation", members=["native.app", "native.spare"]),
        rule(
            "LEAF-SCOPE",
            "external_dependency_scope",
            dependency="leaf",
            allowed_sources=["native.spare"],
        ),
        rule("ALL-EXTERNALS", "complete_external_scope", source="native.app"),
        rule("USERS", "unused_public", source="native.base_crate"),
        rule("CYCLES", "no_component_cycles", level="module"),
        rule(
            "PROVEN",
            "forbidden_dependency",
            source="native.app",
            target="native.base_crate",
            include_type_checking=True,
        ),
    )
    # Keep `#[allow(dead_code)] fn ...` on the same line so line numbers (2 / 5) stay exact
    # while `app` and `spare` avoid undeclared `pub fn` items under strict AD-608.
    prelude = "#[allow(dead_code)] fn fixed() { base_crate::make(); }\n"
    source = "#[allow(dead_code)] fn probe(call: fn()) { call(); }\n"
    if mixed:
        source = (
            "#[allow(dead_code)] fn probe(ptr: fn()) {\n"
            '    #[cfg(feature = "slot")] let call = base_crate::make;\n'
            '    #[cfg(not(feature = "slot"))] let call = ptr;\n'
            '    if cfg!(feature = "slot") { call(); }\n'
            "}\n"
        )
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/Cargo.toml": WORKSPACE.replace('"app"]', '"app", "spare"]'),
            "crates/spare/Cargo.toml": BASE.replace("base-crate", "spare")
            + '\n[dependencies]\nleaf = { path = "../../vendor/leaf" }\n',
            "crates/spare/src/lib.rs": "#[allow(dead_code)] fn spare() { leaf::call(); }\n",
            "vendor/leaf/Cargo.toml": BASE.replace("base-crate", "leaf"),
            "vendor/leaf/src/lib.rs": "pub fn call() {}\n",
            "crates/app/Cargo.toml": APP + "\n[features]\nslot = []\n",
            "crates/app/src/lib.rs": prelude + source,
        },
        components=(base, app, spare),
        rules=rules,
    )
    _declare_import(root)
    result = validate(root)
    assert "frame" in result, result
    frame = result["frame"]
    [uml] = [key for key in frame["rules"] if key.startswith("UML-TARGET-")]
    readers = {"INTERFACE", "REQUIRES", "USERS", uml}
    independent = {"ALL-EXTERNALS", "LEAF-SCOPE", "NO-SPARE", "NO-CYCLES", "CYCLES", "SIBLINGS"}
    assert {key: frame["rules"][key][1] for key in independent} == dict.fromkeys(
        independent, "PASS"
    ), frame["rules"]
    assert frame["rules"]["ASSIGNED"][1] == "PASS", frame["rules"]
    assert frame["rules"]["LAYERS"][1] == "PASS", frame["rules"]
    assert frame["rules"]["PROVEN"][1] == "FAIL", frame["rules"]
    closure_sites = {
        (frame["locations"][site]["path"], frame["locations"][site]["line"])
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row.get("written_cause") == "closure_call"
        for site in row["evidence"]
    }
    if mixed:
        assert {key: frame["rules"][key][1] for key in readers} == dict.fromkeys(
            readers, "UNKNOWN"
        ), frame["explained"]
        proved_sites = {
            (frame["locations"][site]["path"], frame["locations"][site]["line"])
            for row in frame["details"]["PROVEN"]
            for site in row["evidence"]
        }
        assert closure_sites == {("crates/app/src/lib.rs", 5)}, closure_sites
        assert closure_sites <= proved_sites, proved_sites
        assert not [
            row
            for row in frame["windows"]["WINDOWS-ACCEPTED"]
            if row["file"] == "crates/app/src/lib.rs" and row["line"] == 5
        ]
    else:
        [window] = [
            row
            for row in frame["windows"]["WINDOWS-ACCEPTED"]
            if row["file"] == "crates/app/src/lib.rs" and row["line"] == 2
        ]
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
        assert {key: frame["rules"][key][1] for key in readers} == dict.fromkeys(
            readers, "UNKNOWN"
        ), frame["explained"]
        assert readers <= frame["explained"].keys(), frame["explained"]
        linked = frame.get("rule_windows", {})
        assert {
            key
            for key, receipt in linked.items()
            if key != "WINDOWS-ACCEPTED" and window["id"] in receipt["ids"]
        } == readers | independent | {"PROVEN"}
        assert closure_sites == {("crates/app/src/lib.rs", 2)}, closure_sites

        approve(root, "rust_dispatch", [window["runtime_site"]])
        approved = validate(root)["frame"]
        for key in readers:
            assert approved["rules"][key][1] == "UNKNOWN", (
                key,
                approved["rules"],
                approved["explained"],
            )
        assert approved["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", approved["rules"]
        [matched] = [
            row for row in approved["windows"]["WINDOWS-ACCEPTED"] if row["id"] == window["id"]
        ]
        [rejected] = matched["rejected_approvals"]
        assert rejected["reason"] == "human_authorization_missing"
        assert approved["rules"]["ASSIGNED"][1] == "PASS", approved["rules"]
        assert approved["rules"]["PROVEN"][1] == "FAIL", approved["rules"]
        assert {key: approved["rules"][key][1] for key in independent} == dict.fromkeys(
            independent, "PASS"
        ), approved["rules"]
