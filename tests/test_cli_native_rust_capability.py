# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rules 5 and 14: a Rust door rule needs compiler facts.

Missing compiler facts hold rules that need written sites. The source scan can still prove
the file layout (AD-4406).
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import APP, CRATE_RULES, outcome, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache
from test_cli_native_rust_type_reach import _without_rustup

ASSIGNED, REQUIRES, _ = CRATE_RULES
DOORS = (
    REQUIRES,
    rule("INTERFACE", "interface_boundary"),
    rule(
        "FORBIDDEN",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        include_type_checking=True,
    ),
    rule("CYCLES", "no_component_cycles", level="module"),
    rule("EXTERNALS", "complete_external_scope", source="native.app"),
)


def test_unsupported_rule_is_refused_before_compiler_collection(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    allowed = rule("ALLOW", "allowed_dependency", source="native.app", target="native.base_crate")
    root = repository(tmp_path / "project", release_core, rules=(allowed,))
    cache = tmp_path / "compiler-cache"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    code, result = outcome(root, allow_build=True)
    assert code == 2
    assert result["outcome"] == "command_refused"
    assert "ALLOW" in result["refusal"]["message"]
    assert "frame" not in result
    assert not cache.exists()


@pytest.mark.parametrize("configured", [False, True])
def test_rust_uml_import_never_passes_without_compiler_facts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, configured: bool
) -> None:
    root = repository(tmp_path / "uml", release_core, rules=(ASSIGNED,))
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
    if configured:
        monkeypatch.setenv("PATH", _without_rustup(tmp_path))
        monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    code, result = outcome(root, allow_build=configured)
    assert code == 3, result
    # AD-3426: without the permission the rule is UNKNOWN with its cause, as with a failed compiler.
    rows = result["frame"]["rules"]
    assert any(
        key.startswith("UML-TARGET-") and value[1] == "UNKNOWN" for key, value in rows.items()
    ), rows
    assert result.get("status") != "PASS", result


def test_a_door_rule_without_the_permission_is_unknown_with_its_cause(
    tmp_path: Path, release_core: Path
) -> None:
    root = repository(tmp_path / "off", release_core, rules=(ASSIGNED, REQUIRES))
    code, document = outcome(root, "validate", allow_build=False)
    frame = document["frame"]
    assert (code, document["status"]) == (3, "UNKNOWN"), document
    assert frame["rules"]["ASSIGNED"][1] == "PASS", frame["rules"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    reasons = [hold["reason"] for hold in frame["rule_holds"]["REQUIRES"]]
    assert any("operator_not_allowed" in why for why in reasons), reasons


def test_missing_compiler_users_cannot_convict_a_reexport(
    tmp_path: Path, release_core: Path
) -> None:
    root = repository(
        tmp_path / "off",
        release_core,
        files={
            "crates/base/src/lib.rs": "mod inner;\npub use inner::actual as public;\n",
            "crates/base/src/inner.rs": "pub fn actual() {}\n",
            "crates/app/src/lib.rs": "pub fn run() { base_crate::public(); }\n",
        },
        rules=(
            rule("USERS", "unused_public", source="native.base_crate.inner"),
            rule(
                "SIZE",
                "limit",
                metric="physical_lines",
                unit="file",
                source={"include": ["**/*.rs"]},
                max=1,
            ),
        ),
    )
    _, document = outcome(root, allow_build=False)
    frame = document["frame"]
    assert frame["rules"]["USERS"][1] == "UNKNOWN", frame["rules"]
    assert any("operator_not_allowed" in hold["reason"] for hold in frame["rule_holds"]["USERS"])
    assert not any(row["rule"] == "USERS" for row in frame["verification"]["findings"])
    assert frame["rules"]["SIZE"][1] == "FAIL"


def test_a_layout_only_rust_contract_without_facts_is_not_refused(
    tmp_path: Path, release_core: Path
) -> None:
    root = repository(tmp_path / "layout", release_core, rules=(ASSIGNED,))
    code, document = outcome(root, "validate", allow_build=False)
    assert "Rust door rules need compiler facts" not in json.dumps(document)
    assert document["frame"]["rules"]["ASSIGNED"][1] == "PASS", document["frame"]["explained"]
    assert code in (0, 3)

    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["rules"].append(REQUIRES)
    path.write_text(json.dumps(contract))
    commit_tree(root)
    changed = validate(root, allow_build=False)["frame"]
    assert changed["rules"]["ASSIGNED"][1] == "PASS"
    assert changed["rules"]["REQUIRES"][1] == "UNKNOWN"
    assert changed["collection_gaps"] == document["frame"]["collection_gaps"]


@pytest.mark.parametrize(
    ("name", "kind"), [("REQUIRES", "CompleteRequires"), ("INTERFACE", "InterfaceBoundary")]
)
def test_without_the_permission_a_written_import_fails_and_each_door_is_unknown(
    tmp_path: Path, release_core: Path, name: str, kind: str
) -> None:
    root = repository(
        tmp_path / "off",
        release_core,
        {
            "crates/app/src/lib.rs": (
                "use base_crate::make;\n#[allow(dead_code)]\nfn run() { make(); }\n"
            )
        },
        rules=DOORS,
    )
    code, result = outcome(root, allow_build=False)
    # #3118: the written import proves the forbidden dependency. Each door still needs the compiler.
    assert code == 1, result
    frame = result["frame"]
    assert frame["rules"]["FORBIDDEN"][1] == "FAIL", frame["rules"]
    findings = frame["verification"]["findings"]
    assert [
        (row["rule"], row["source"], row["target"], place["path"], place["line"])
        for row in findings
        for place in row["locations"]
    ] == [("FORBIDDEN", "native.app", "native.base_crate", "crates/app/src/lib.rs", 1)]
    assert result["frame"]["rules"][name][1] == "UNKNOWN", result["frame"]["rules"]
    reasons = [hold["reason"] for hold in result["frame"]["rule_holds"][name]]
    assert any("operator_not_allowed" in why for why in reasons), (kind, reasons)


def test_each_door_is_unknown_when_the_configured_compiler_fails(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = repository(
        tmp_path / "project",
        release_core,
        {
            "crates/app/src/lib.rs": (
                "use base_crate::make;\n#[allow(dead_code)]\nfn run() { make(); }\n"
            )
        },
        rules=DOORS,
    )
    monkeypatch.setenv("PATH", _without_rustup(tmp_path))
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    code, result = outcome(root)
    assert code == 3, result
    assert {
        entry["id"]: result["frame"]["rules"][entry["id"]][1] for entry in DOORS
    } == dict.fromkeys((entry["id"] for entry in DOORS), "UNKNOWN"), result
    assert any(
        "compiler type-reach facts are unavailable" in gap["reason"]
        for gap in result["frame"]["collection_gaps"]
    ), result


@needs_rustc_dev
@pytest.mark.parametrize(
    "source",
    [
        pytest.param("pub fn f(_: &renamed::surface::T) {}", id="written-type"),
        pytest.param("pub fn f(x: &renamed::surface::T) { x.method(); }", id="method-owner"),
        pytest.param("pub fn f() { renamed::probe!(); }", id="macro-owner"),
    ],
)
@pytest.mark.parametrize(
    "allowed_source",
    [None, "native.app", "native.base_crate"],
    ids=["undeclared", "allowed", "outside-scope"],
)
def test_external_scope_reads_the_written_facade(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    allowed_source: str | None,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    complete = rule("EXTERNALS-DECLARED", "complete_external_scope", source="native.app")
    rules = (complete,)
    if allowed_source is not None:
        rules += (
            rule(
                "FACADE-SCOPE",
                "external_dependency_scope",
                dependency="api",
                allowed_sources=[allowed_source],
            ),
        )
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "vendor/api/Cargo.toml": '[package]\nname = "api"\nversion = "0.0.0"\n'
            'edition = "2021"\n'
            '[dependencies]\nimplementation = { path = "../implementation" }\n[workspace]\n',
            "vendor/api/src/lib.rs": "pub use implementation::{probe, surface};\n",
            "vendor/implementation/Cargo.toml": '[package]\nname = "implementation"\n'
            'version = "0.0.0"\nedition = "2021"\n[workspace]\n',
            "vendor/implementation/src/lib.rs": (
                "pub mod surface { pub struct T; impl T { pub fn method(&self) {} } }\n"
                "#[macro_export] macro_rules! probe { () => {{ 1 }}; }\n"
            ),
            "crates/app/Cargo.toml": APP
            + 'renamed = { package = "api", path = "../../vendor/api" }\n',
            "crates/app/src/lib.rs": source,
        },
        rules=rules,
    )
    subprocess.run(
        ["cargo", "check", "--locked", "--offline", "--target-dir", str(tmp_path / "oracle")],
        cwd=root / "crates",
        check=True,
        capture_output=True,
    )
    frame = validate(root)["frame"]
    expected = {"EXTERNALS-DECLARED": "FAIL" if allowed_source is None else "PASS"}
    if allowed_source is not None:
        expected["FACADE-SCOPE"] = "PASS" if allowed_source == "native.app" else "FAIL"
    for identifier, status in expected.items():
        assert frame["rules"][identifier][1] == status, frame["explained"]
        rows = frame["details"].get(identifier, [])
        assert {row["target"] for row in rows} == ({"api"} if status == "FAIL" else set()), rows


@needs_rustc_dev
@pytest.mark.parametrize(
    "caller",
    [
        "pub fn run() { invoke(base_crate::make); }\n",
        "pub fn run() { invoke(|| base_crate::make()); }\n",
        "",
        "pub fn run(call: fn()) { invoke(call); }\n",
        "pub fn run(call: fn()) { invoke(base_crate::make); invoke(call); }\n",
    ],
    ids=["function-item", "closure", "no-instance", "function-pointer", "mixed-instances"],
)
def test_observed_instances_do_not_close_a_generic_callback_site(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    caller: str,
) -> None:
    """AD-2260 rules 6, 12 and 15: observed instances do not prove written coverage."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    complete = rule("EXTERNALS-DECLARED", "complete_external_scope", source="native.app")
    callback = rule(
        "CALLBACK",
        "forbidden_dependency",
        source="native.app",
        target="native.app.other",
        include_type_checking=True,
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/src/lib.rs": "pub fn invoke<F: Fn()>(call: F) { call(); }\n"
            + caller
            + "mod other;\n",
            "crates/app/src/other.rs": "pub fn other() {}\n",
        },
        rules=(complete, callback),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["EXTERNALS-DECLARED"][1] == "PASS", frame["explained"]
    assert frame["rules"]["CALLBACK"][1] == "UNKNOWN", frame["explained"]
    locations = {
        (frame["locations"][key]["path"], frame["locations"][key]["line"])
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row["rule"] == "CALLBACK" and row.get("written_cause") == "generic_or_virtual"
        for key in row["evidence"]
    }
    assert locations == {("crates/app/src/lib.rs", 1)}


def test_an_unbound_external_path_holds_external_scope(tmp_path: Path, release_core: Path) -> None:
    complete = rule("EXTERNALS-DECLARED", "complete_external_scope", source="native.app")
    root = repository(
        tmp_path / "repo",
        release_core,
        {"crates/app/src/lib.rs": "use missing_external::item;\n"},
        rules=(complete,),
    )
    check = subprocess.run(
        ["cargo", "check", "--offline"], cwd=root / "crates", capture_output=True, text=True
    )
    assert check.returncode != 0 and "missing_external" in check.stderr, check.stderr
    frame = validate(root)["frame"]
    assert frame["rules"]["EXTERNALS-DECLARED"][1] == "UNKNOWN", frame["explained"]
    assert "cargo_check_failed" in frame["explained"]["EXTERNALS-DECLARED"]


@needs_rustc_dev
@pytest.mark.parametrize("uses_name", [False, True])
@pytest.mark.parametrize("build_script", [False, True], ids=["library", "build-script"])
def test_unused_public_reads_compiler_users_through_a_reexport(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    uses_name: bool,
    build_script: bool,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    caller = "build.rs" if build_script else "src/lib.rs"
    body = "base_crate::public();" if uses_name else "base_crate::different::actual();"
    unused = rule("HAS-USER", "unused_public", source="native.base_crate.implementation")
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/Cargo.toml": APP
            + '[build-dependencies]\nbase-crate = { path = "../base" }\n',
            "crates/app/src/lib.rs": "",
            f"crates/app/{caller}": f"pub fn main() {{ {body} }}",
            "crates/base/src/lib.rs": (
                "mod implementation; pub use implementation::actual as public; "
                "pub mod different { pub fn actual() {} }"
            ),
            "crates/base/src/implementation.rs": "pub fn actual() {}",
        },
        rules=(unused,),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["HAS-USER"][1] == ("PASS" if uses_name else "FAIL"), frame["explained"]
