# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1136: a `PartialEq::eq` call with a compiler-selected impl is an edge.

`a` compares two values with `==`. The factory `c` makes the values. `b` defines the type and its
`PartialEq`, which counts its calls. `a` writes no name of `b`. The compiler resolves the call to
the `eq` of `b`, so `a -> b` is a proven dependency. A contract that does not allow it fails.

A site that the driver does not resolve stays a gap. Here it is a `Display` impl in `d`, and the
pair `a -> d` stays UNKNOWN. The oracle is `cargo run`: the counter shows that the impl runs.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import runtime_statuses as statuses
from rust_repository import CRATE_RULES, component, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = [
    pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo is the oracle"),
    needs_rustc_dev,
]

NO_A_TO_B = rule(
    "NO-A-TO-B",
    "forbidden_dependency",
    source="native.app.a",
    target="native.app.b",
    include_type_checking=True,
)
NO_NAME_Y = {
    **NO_A_TO_B,
    "id": "NO-NAME-Y",
    "target_symbol": "Y",
    "source_symbol_only": True,
}
NO_A_TO_D = {**NO_A_TO_B, "id": "NO-A-TO-D", "target": "native.app.d"}
MODULE_CYCLE = rule("MODULE-CYCLE", "no_component_cycles", level="module")

LIB = "pub mod a;\npub mod b;\npub mod c;\npub mod d;\n"
B = """use std::sync::atomic::{AtomicUsize, Ordering};

static HITS: AtomicUsize = AtomicUsize::new(0);

pub struct Y;

impl PartialEq for Y {
    fn eq(&self, _other: &Y) -> bool {
        HITS.fetch_add(1, Ordering::SeqCst);
        true
    }
}

pub fn hits() -> usize {
    HITS.load(Ordering::SeqCst)
}
"""
D = """pub struct Z;

impl std::fmt::Display for Z {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "z")
    }
}
"""
C = """pub fn make() -> crate::b::Y {
    crate::b::Y
}

pub fn made() -> crate::d::Z {
    crate::d::Z
}
"""
A = """pub fn same() -> bool {
    crate::c::make() == crate::c::make()
}

pub fn shown() -> String {
    format!("{}", crate::c::made())
}
"""
BACK = A + "\npub fn back() -> bool {\n    crate::a::same()\n}\n"
# The oracle is outside the scan roots: it only runs the code of the fixture.
ORACLE = {
    "oracle/Cargo.toml": '[package]\nname = "oracle"\nversion = "0.0.0"\nedition = "2021"\n'
    '[dependencies]\napp = { path = "../crates/app" }\n[workspace]\n',
    "oracle/src/main.rs": "fn main() {\n    assert!(app::a::same());\n"
    '    println!("{}", app::b::hits());\n}\n',
}


def _app(files: dict[str, str]) -> dict[str, str]:
    return {f"crates/app/src/{name}": text for name, text in files.items()}


SOURCES = {
    **_app({"lib.rs": LIB, "b.rs": B, "c.rs": C, "d.rs": D, "a.rs": A}),
    **ORACLE,
}


def _parts(
    a_needs: tuple[str, ...], ports: dict[str, list[str]] | None = None
) -> tuple[dict[str, Any], ...]:
    """Each module of the app is a component, so each crossing needs a `requires`."""

    def part(label: str, modules: list[str], needs: tuple[str, ...]) -> dict[str, Any]:
        found = {**component(label, "app", needs), "packages": [], "exact_modules": modules}
        if label == "a":
            for entry in found["requires"]:
                if entry["component"] in (ports or {}):
                    entry["through"] = ports[entry["component"]] if ports else []
        return found

    parts = (
        component("base", "base_crate"),
        part("root", ["native.app", "native.app.cargo_toml"], ("base", "a", "b", "c", "d")),
        part("a", ["native.app.a"], a_needs),
        part("b", ["native.app.b"], ()),
        part("c", ["native.app.c"], ("b", "d")),
        # v6 grants operations: `b` re-exports these two items of `d`, so `d` publishes them.
        {**part("d", ["native.app.d"], ()), "public": ["native.app.d:hits", "native.app.d:Y"]},
    )
    # A grant item `native.app:Y` is the operation `Y`: `b` must not publish its own `Y`, or
    # the grant would name that one and not the parent module.
    named = ports is not None and "b" in ports
    parts[3]["public"] = ["native.app.b:hits"] if named else ["native.app.b:Y"]
    parts[4]["public"] = ["native.app.c:made", "native.app.c:make"]
    parts[5]["public"] = ["native.app.d:Z"]
    return parts


def _scan(
    tmp_path: Path,
    core: Path,
    monkeypatch: pytest.MonkeyPatch,
    a_needs: tuple[str, ...] = ("c",),
    files: dict[str, str] | None = None,
    rules: tuple[dict[str, Any], ...] = (),
    ports: dict[str, list[str]] | None = None,
) -> tuple[Path, dict[str, Any]]:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        core,
        {**SOURCES, **(files or {})},
        components=_parts(a_needs, ports),
        rules=(*CRATE_RULES[1:], *rules),
    )
    return root, validate(root)


def _cargo_run(root: Path) -> str:
    env = {**os.environ, "CARGO_TARGET_DIR": str(root.parent / "target")}
    manifest = root / "oracle/Cargo.toml"
    command = ["cargo", "run", "--quiet", "--offline", "--manifest-path", str(manifest)]
    done = subprocess.run(command, capture_output=True, text=True, env=env, check=False)
    assert done.returncode == 0, done.stderr
    return done.stdout.strip()


def test_the_selected_eq_runs_and_the_contract_that_forbids_it_fails(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, result = _scan(tmp_path, release_core, monkeypatch, rules=(NO_A_TO_B,))
    assert _cargo_run(root) == "1", "the selected impl of b runs once"
    found = statuses(result)
    assert found["NO-A-TO-B"] == "FAIL", result["frame"]["collection_gaps"]
    assert found["REQUIRES"] == "FAIL", "a -> b crosses components with no requires"


def test_an_inferred_field_owner_supplies_a_forbidden_door(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files = _app(
        {
            "a.rs": "pub fn same() -> bool {\n    crate::c::make().ready\n}\n",
            "b.rs": "pub struct Y { pub ready: bool }\npub fn hits() -> usize { 0 }\n",
            "c.rs": "pub fn make() -> crate::b::Y { crate::b::Y { ready: true } }\n",
        }
    )
    root, result = _scan(tmp_path, release_core, monkeypatch, files=files, rules=(NO_A_TO_B,))
    assert _cargo_run(root) == "0"
    frame = result["frame"]
    assert statuses(result)["NO-A-TO-B"] == "FAIL", frame["explained"]
    assert any(
        frame["locations"][evidence]["path"] == "crates/app/src/a/mod.rs"
        and frame["locations"][evidence]["line"] == 2
        for row in frame["details"]["NO-A-TO-B"]
        for evidence in row["evidence"]
    )


def test_the_violation_cites_the_call_of_the_compiler(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _, result = _scan(tmp_path, release_core, monkeypatch, rules=(NO_A_TO_B,))
    rows = result["frame"]["details"]["NO-A-TO-B"]
    assert {(row["source"], row["target"]) for row in rows} == {("native.app.a", "native.app.b")}
    [row] = rows
    cited = {
        result["frame"]["locations"][evidence]["path"]: result["frame"]["locations"][evidence][
            "line"
        ]
        for evidence in row["evidence"]
    }
    assert cited == {"crates/app/src/a/mod.rs": 2}, "the call `==` in a.rs, line 2"


def test_a_direct_grant_covers_the_selected_impl(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _, result = _scan(tmp_path, release_core, monkeypatch, a_needs=("c", "b", "d"))
    frame = result["frame"]
    assert "REQUIRES" not in frame["details"]
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]
    assert "REQUIRES" not in frame.get("rule_holds", {})


def test_a_rule_that_counts_written_names_ignores_the_compiler_edge(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-924: execution alone is no name. `a` never writes `Y`, so a rule of names passes."""
    _, result = _scan(tmp_path, release_core, monkeypatch, rules=(NO_NAME_Y,))
    assert statuses(result)["NO-NAME-Y"] == "PASS"


def test_a_symbol_port_at_a_parent_module_fails_without_a_binding(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The parent module does not bind `Y`, so the port cannot grant its identity."""
    ports = {"b": ["native.app:Y"]}
    _, result = _scan(tmp_path, release_core, monkeypatch, a_needs=("c", "b", "d"), ports=ports)
    assert statuses(result)["REQUIRES"] == "FAIL"
    # The grant is by the exact item: the port at the parent module covers NO operation of `b`.
    # `c` has its own gap, so the row of `a` itself is the proof (a by-name join would drop it).
    frame = result["frame"]
    rows = {
        (row["source"], row["target"], row["cause"], frame["locations"][key]["path"])
        for row in frame["details"]["REQUIRES"]
        for key in row["evidence"]
    }
    assert (
        "native.app.a",
        "native.app.b:Y",
        "missing dependency port",
        "crates/app/src/a/mod.rs",
    ) in rows, rows


def test_a_facade_port_fails_without_a_re_export_of_the_type(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The port names a module that does not publish the type."""
    ports = {"b": ["native.app.c"]}
    _, result = _scan(tmp_path, release_core, monkeypatch, a_needs=("c", "b", "d"), ports=ports)
    assert statuses(result)["REQUIRES"] == "FAIL"


def test_a_module_port_covers_the_selected_impl(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    ports = {"b": ["native.app.b"], "d": ["native.app.d"]}
    _, result = _scan(tmp_path, release_core, monkeypatch, a_needs=("c", "b", "d"), ports=ports)
    frame = result["frame"]
    # KNOWN FALSE FAIL (AD-2403: an impl in a third module is no caller door). v6 has no module
    # port, so the old grant cannot be written: the edge `a -> d` of the selected impl is judged
    # and FAILs. Never PASS; the old PASS needs the AD-2403 rule in Eval.
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    # The grants join their operation by the exact item: `b` and `d` publish only what they list, so
    # the missing grant of `d` reads `missing dependency port`, and a missing grant of `b` an edge.
    assert {row["cause"] for row in frame["details"]["REQUIRES"]} == {
        "undeclared component dependency",
        "missing dependency port",
    }


def test_a_return_edge_closes_a_cycle_with_the_edge_of_the_compiler(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files = {
        "crates/app/src/b.rs": B + "\npub fn back() -> bool {\n    crate::a::same()\n}\n",
    }
    _, result = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        a_needs=("c", "b", "d"),
        files=files,
        rules=(MODULE_CYCLE,),
    )
    assert statuses(result)["MODULE-CYCLE"] == "FAIL", result["frame"]["collection_gaps"]


def test_a_derived_partial_eq_is_selected_like_a_written_one(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    derived = "#[derive(PartialEq)]\npub struct Y;\n\npub fn hits() -> usize {\n    0\n}\n"
    files = {"crates/app/src/b.rs": derived}
    _, result = _scan(tmp_path, release_core, monkeypatch, files=files, rules=(NO_A_TO_B,))
    assert statuses(result)["NO-A-TO-B"] == "FAIL"


NO_SITE = {
    "a value that is only held": {
        "a.rs": "pub fn same() -> bool {\n    let _y = crate::c::make();\n    true\n}\n"
    },
    "a comparison through references": {
        "a.rs": "pub fn same() -> bool {\n    &crate::c::make() == &crate::c::make()\n}\n"
    },
    "a generic helper": {
        "a.rs": "fn eq_of<T: PartialEq>(x: &T, y: &T) -> bool {\n    x == y\n}\n\n"
        "pub fn same() -> bool {\n    eq_of(&crate::c::make(), &crate::c::make())\n}\n"
    },
    "a comparison in an inline test module": {
        "a.rs": "pub fn same() -> bool {\n    true\n}\n\n#[cfg(test)]\nmod tests {\n"
        "    #[test]\n    fn same_values() {\n"
        "        assert!(crate::c::make() == crate::c::make());\n    }\n}\n"
    },
    "a drop": {
        "b.rs": B + "\nimpl Drop for Y {\n    fn drop(&mut self) {}\n}\n",
        "a.rs": "pub fn same() -> bool {\n    let _y = crate::c::make();\n    true\n}\n",
    },
    "a boxed trait object": {
        "c.rs": C + "\npub trait Same {\n    fn same(&self) -> bool;\n}\n\n"
        "impl Same for crate::b::Y {\n    fn same(&self) -> bool {\n"
        "        *self == crate::b::Y\n    }\n}\n\n"
        "pub fn boxed() -> Box<dyn Same> {\n    Box::new(crate::b::Y)\n}\n",
        "a.rs": "pub fn same() -> bool {\n    crate::c::boxed().same()\n}\n",
    },
}


@pytest.mark.parametrize("name", list(NO_SITE))
def test_a_form_without_a_resolved_site_is_no_proven_dependency(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    """The driver reads a concrete `eq` call only. A form that it cannot resolve stays a gap."""
    files = _app(NO_SITE[name])
    _, result = _scan(tmp_path, release_core, monkeypatch, files=files, rules=(NO_A_TO_B,))
    frame = result["frame"]
    # The rule alone: no written dependency is proven (door row PASS, no violation, no
    # hold). A runtime FAIL
    # can only come from an open window that links to the rule (AD-2260 rule 9), never from
    # a proven edge.
    assert frame["rules"]["NO-A-TO-B"][1] == "PASS", frame["rules"]
    assert "NO-A-TO-B" not in frame["details"] and "NO-A-TO-B" not in frame.get("rule_holds", {})
    linked = frame.get("rule_windows", {}).get("NO-A-TO-B", {}).get("ids", ())
    assert statuses(result)["NO-A-TO-B"] != "FAIL" or linked, frame.get("rule_windows")


FACADE_SOURCES = {
    **ORACLE,
    **_app(
        {
            "lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "d.rs": B,
            "b.rs": "pub use crate::d::{hits, Y};\n\npub fn make() -> Y {\n    Y\n}\n",
            "a.rs": "pub fn same() -> bool {\n    crate::b::make() == crate::b::make()\n}\n",
        }
    ),
}


def _facade_parts(a_entries: tuple[str, ...]) -> tuple[dict[str, Any], ...]:
    def part(label: str, modules: list[str], needs: tuple[str, ...]) -> dict[str, Any]:
        return {**component(label, "app", needs), "packages": [], "exact_modules": modules}

    found = (
        component("base", "base_crate"),
        part("root", ["native.app", "native.app.cargo_toml"], ("base", "a", "b", "d")),
        part("a", ["native.app.a"], a_entries),
        part("b", ["native.app.b"], ("d",)),
        # v6 grants operations: `b` re-exports these two items of `d`, so `d` publishes them.
        {**part("d", ["native.app.d"], ()), "public": ["native.app.d:hits", "native.app.d:Y"]},
    )
    for entry in found[2]["requires"]:
        entry["through"] = ["native.app.b"]
    return found


def test_an_impl_that_no_allowed_route_publishes_still_fails(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The same code, but `a` has no entry for `b`: no allowed facade re-exports the type."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        FACADE_SOURCES,
        components=_facade_parts(()),
        rules=(*CRATE_RULES[1:],),
    )
    assert statuses(validate(root))["REQUIRES"] == "FAIL"
