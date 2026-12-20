# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Marker-6 policies through the installed entry point, including their proof and origin."""

from pathlib import Path

import pytest
from contract_projects import PYTHON_DEFAULTS, project, rule
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_native_python_imports import edit_json, rows, verdict
from test_explorer_review_query import make_repo, provider_ops, req, scan_repo

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint

PAGE = "src/app/page.py"
LITERALS = "PYTHON-DEFAULT/app/string_literal_compare"
PARSE = "app.page.parse"
EXCEPTION = rule(
    "WIRE",
    "forbidden_construct",
    source="app",
    constructs=["string_literal_compare"],
    exact_sources=[PARSE],
)


def test_defaults_cover_only_the_python_inventory(release_core: Path, tmp_path: Path) -> None:
    source = """def read(x):
    getattr(x, 'field')
    hasattr(x, 'field')
    setattr(x, 'field', 1)
    delattr(x, 'field')
    return x == 'ready'
"""
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}))
    frame = result["frame"]
    assert result["exit_code"] == 1
    assert frame["verification"]["declared_rules_count"] == 0
    assert frame["verification"]["builtin_checks_count"] == 7
    for line, kind in enumerate(
        ("getattr", "hasattr", "setattr", "delattr", "string_literal_compare"), start=2
    ):
        identifier = f"PYTHON-DEFAULT/app/{kind}"
        assert rows(result)[identifier] == "FAIL"
        (detail,) = frame["details"][identifier]
        assert detail["source"] == f"app.page.read ({kind})"
        location = frame["locations"][detail["evidence"][0]]
        assert (location["path"], location["line"]) == (PAGE, line)


def test_used_exception_is_visible(release_core: Path, tmp_path: Path) -> None:
    source = "def parse(x):\n    return x == 'ready'\n"
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION]))
    frame = result["frame"]
    assert rows(result)["WIRE"] == result["status"] == "CONDITIONAL_PASS"
    assert PARSE in result["label"]
    assert frame["premises"] == {"WIRE": [{"kind": "exact_source", "subject": PARSE}]}
    assert LITERALS not in rows(result)
    assert frame["verification"]["declared_rules_count"] == 1
    assert frame["verification"]["builtin_checks_count"] == 6


def test_file_observations_do_not_change_construct_decisions(
    release_core: Path, tmp_path: Path
) -> None:
    source = "def parse(x):\n    return x == 'ready'\n"
    size = {
        "source": {"include": ["src/**/*.py"]},
        "max": 1,
    }
    enforced = rule(
        "SIZE-ENFORCE", "limit", metric="physical_lines", unit="file", effect="enforce", **size
    )
    warning = rule(
        "SIZE-WARN", "limit", metric="physical_lines", unit="file", effect="warn", **size
    )
    root = project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION, enforced])
    before = verdict(release_core, root)["frame"]
    edit_json(root, ".archkeel.json", lambda doc: doc["rules"].insert(0, warning))
    after = verdict(release_core, root)["frame"]
    assert after["rules"] == before["rules"]
    assert after.get("rule_holds") == before.get("rule_holds")
    assert after["details"] == before["details"]
    assert after["rules"]["WIRE"][1] == "CONDITIONAL_PASS"
    assert after["rules"]["SIZE-ENFORCE"][1] == "FAIL"
    assert LITERALS not in after["rules"]
    assert "SIZE-WARN" not in after["rules"]
    assert {"WIRE", "SIZE-ENFORCE"}.isdisjoint(after["engineering"])
    observation = after["engineering"]["SIZE-WARN"]
    assert observation["complete"] and len(observation["sites"]) == 1


@pytest.mark.parametrize(
    "source",
    [
        "def parse(x=x == 'bad'): pass",
        "def parse(x: value == 'bad'): pass",
        "def parse() -> (value == 'bad'): pass",
        "@decorate(x == 'bad')\ndef parse(): pass",
        "def parse(): return lambda x: x == 'bad'",
        "def parse():\n    def nested(x): return x == 'bad'",
        "def parse(x): return x == 'ok'\ndef other(x): return x == 'bad'",
    ],
)
def test_exception_stops_at_the_named_function(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION]))
    assert rows(result)["WIRE"] == "FAIL"
    (detail,) = result["frame"]["details"]["WIRE"]
    assert detail["source"] != f"{PARSE} (string_literal_compare)"
    assert "WIRE" not in result["frame"].get("premises", {})


@pytest.mark.parametrize(
    "change",
    [
        {"allowed_sources": ["app"], "exact_sources": []},
        {"decided_by": "agent"},
        {"constructs": ["string_literal_compare", "getattr"]},
        {"exact_sources": ["app.page"]},
    ],
)
def test_broad_or_unauthorized_permissions_cannot_turn_off_the_default(
    release_core: Path, tmp_path: Path, change: dict[str, object]
) -> None:
    source = "def parse(x): return x == 'ready'\n"
    tree = project(tmp_path, "python", {PAGE: source}, rules=[{**EXCEPTION, **change}])
    result = verdict(release_core, tree)
    assert rows(result)[LITERALS] == "FAIL"
    assert "WIRE" not in result["frame"].get("premises", {})


def test_exception_never_approves_another_construct_or_a_window(
    release_core: Path, tmp_path: Path
) -> None:
    source = "def parse(x): return getattr(x, x.name) == 'ready'\n"
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION]))
    assert rows(result)["WIRE"] == "CONDITIONAL_PASS"
    assert rows(result)["PYTHON-DEFAULT/app/getattr"] == "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert result["exit_code"] == 1


def test_a_private_refactor_keeps_the_boundary_but_a_new_crossing_fails(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import read\n",
        "def read(x): return x\n",
        provider_ops(("read", None)),
        req(["api"]),
    )
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    before = verdict(release_core, root)
    assert before["status"] == "PASS", rows(before)
    (root / "src/app/provider/api.py").write_text(
        "def internal(x): return x == 'ready'\ndef read(x): return internal(x)\n"
    )
    commit_tree(root)
    after = verdict(release_core, root)
    assert after["status"] == "PASS" and rows(after) == rows(before)
    assert after["frame"]["engineering"][LITERALS]["sites"]
    (root / "src/app/consumer/use.py").write_text("from app.provider.api import internal\n")
    commit_tree(root)
    denied = verdict(release_core, root)
    assert rows(denied)["REQUIRES"] == rows(denied)["PRIVATE"] == "FAIL"
    verification = denied["frame"]["verification"]
    (crossing,) = verification["related_crossings"]
    assert crossing["rules"] == ["PRIVATE", "REQUIRES"]
    assert crossing["finding_ids"] == [row["id"] for row in verification["findings"]]
    assert crossing["binding"] == "app.provider.api:internal"
    assert (
        "consumer -> provider via app.provider.api:internal (PRIVATE, REQUIRES)"
        in command(release_core, root, "--text").stdout
    )
    (root / "src/app/consumer/use.py").write_text(
        "from app.provider.api import internal\nfrom app.provider.api import internal as other\n"
    )
    commit_tree(root)
    repeated = verdict(release_core, root)["frame"]["verification"]
    first, second = repeated["related_crossings"]
    assert set(first["finding_ids"]).isdisjoint(second["finding_ids"])


def test_structural_observations_reach_cli_and_explorer(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    source = "def parse(x):\n    return x == 'ready'\n"
    root = project(
        tmp_path / "repo", "python", {PAGE: source}, rules=[rule("C", "no_component_cycles")]
    )
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    result = verdict(release_core, root)
    frame = result["frame"]
    assert result["status"] == "PASS"
    assert rows(result) == {"C": "PASS", "WINDOWS-ACCEPTED": "PASS", "FIXED-RUNTIME-LOAD": "PASS"}
    assert frame["verification"]["builtin_checks_count"] == 2
    assert not frame["verification"]["findings"]
    assert frame["engineering"].keys() == PYTHON_DEFAULTS.keys()
    assert "engineering_unavailable" not in frame
    assert frame["engineering"]["PYTHON-DEFAULT/app/getattr"] == {
        "complete": True,
        "holds": [],
        "sites": [],
    }
    group = frame["engineering"][LITERALS]
    assert group["complete"] and not group["holds"]
    (site,) = group["sites"]
    assert site["source"] == PARSE and site["fact_ids"]
    place = frame["locations"][site["evidence"][0]]
    assert (place["path"], place["line"]) == (PAGE, 2)
    text = command(release_core, root, "--text").stdout
    assert "Engineering observations" in text and f"{PAGE}:2" in text
    snap, identity = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    current, digests = unpack_fingerprint(identity)
    page = query(
        snap,
        root,
        "engineering_review",
        {"view": "contract", "rule": LITERALS},
        current=current,
        digests=digests,
    )
    coverage, observed = page["items"]
    assert coverage["complete"] and not page["truncated"]
    assert observed["kind"] == "engineering observation" and "status" not in observed
    assert observed["fact_ids"] == site["fact_ids"] and observed["locations"] == [place]


@pytest.mark.parametrize("effect", [{}, {"effect": "enforce"}])
def test_structural_mode_keeps_explicit_rules_windows_and_holds(
    release_core: Path, tmp_path: Path, effect: dict[str, str]
) -> None:
    source = "f = setattr\ndef parse(x): return getattr(x, x.name) == 'ready'\n"
    strict = {**EXCEPTION, "exact_sources": [], **effect}
    root = project(tmp_path, "python", {PAGE: source}, rules=[strict])
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    result = verdict(release_core, root)
    assert rows(result)["WIRE"] == "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
    frame = result["frame"]
    assert (
        frame["engineering"][LITERALS]["sites"][0]["evidence"]
        == frame["details"]["WIRE"][0]["evidence"]
    )
    partial = frame["engineering"]["PYTHON-DEFAULT/app/setattr"]
    assert not partial["complete"] and partial["holds"] and not partial["sites"]
    assert partial["holds"][0]["reason"]


def test_warning_preserves_the_denied_import_without_binding_it(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import read\n",
        "def read(): pass\ndef reset(): pass\n",
        provider_ops(("read", None), ("reset", None)),
        req(["api.read"]),
    )
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    edit_json(root, ".archkeel.json", lambda doc: doc["rules"][0].update(effect="enforce"))
    enforced = verdict(release_core, root)
    assert enforced["status"] == rows(enforced)["REQUIRES"] == "PASS"
    assert enforced["exit_code"] == 0
    edit_json(root, ".archkeel.json", lambda doc: doc["rules"][0].update(effect="warn"))
    valid = verdict(release_core, root)
    assert valid["status"] == "PASS"
    assert valid["frame"]["engineering"]["REQUIRES"]["sites"] == []
    path = "src/app/consumer/use.py"
    (root / path).write_text("from app.provider.api import reset\n")
    commit_tree(root)
    warning = verdict(release_core, root)
    assert warning["status"] == "PASS" and warning["exit_code"] == valid["exit_code"] == 0
    frame = warning["frame"]
    assert "REQUIRES" not in rows(warning) and not frame["verification"]["findings"]
    group = frame["engineering"]["REQUIRES"]
    assert group["effect"] == "warn" and group["complete"]
    (site,) = group["sites"]
    assert frame["rule_rationales"]["REQUIRES"] == "Only granted operations."
    location = frame["locations"][site["evidence"][0]]
    assert (location["path"], location["line"]) == (path, 1)
    edit_json(root, ".archkeel.json", lambda doc: doc["rules"][0].update(effect="enforce"))
    denied = verdict(release_core, root)
    assert rows(denied)["REQUIRES"] == "FAIL" and denied["exit_code"] == 1
    assert denied["frame"]["details"]["REQUIRES"] == [site]
    assert "REQUIRES" not in denied["frame"]["engineering"]


def test_incomplete_warning_keeps_its_hold_outside_the_run(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(
        tmp_path, "python", {PAGE: "f = setattr\n"}, rules=[rule("C", "no_component_cycles")]
    )
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    before = verdict(release_core, root)
    warning = rule("W", "forbidden_construct", effect="warn", source="app", constructs=["setattr"])
    edit_json(root, ".archkeel.json", lambda doc: doc["rules"].append(warning))
    after = verdict(release_core, root)
    assert after["status"] == before["status"] and rows(after) == rows(before)
    group = after["frame"]["engineering"]["W"]
    assert not group["complete"] and group["holds"] and not group["sites"]


def test_signature_warning_alone_cannot_prove_a_run(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, "python", {PAGE: "LIMIT = 'three'\n"})
    warning = rule("TYPES", "signature_conformity", effect="warn")
    constant = {"name": "LIMIT", "binding": "app.page:LIMIT", "type": "integer"}
    edit_json(
        root,
        ".archkeel.json",
        lambda doc: doc.update(
            contract_mode="static_structure", constants=[constant], rules=[warning]
        ),
    )
    result = verdict(release_core, root)
    assert result["status"] == "UNKNOWN"
    assert result["frame"]["engineering"]["TYPES"]["sites"]


def test_written_warning_cannot_replace_a_binding_default(
    release_core: Path, tmp_path: Path
) -> None:
    warning = {**EXCEPTION, "exact_sources": [], "effect": "warn"}
    root = project(
        tmp_path,
        "python",
        {PAGE: "def parse(x): return x == 'ready'\n"},
        rules=[rule("C", "no_component_cycles"), warning],
    )
    result = verdict(release_core, root)
    assert result["status"] == rows(result)[LITERALS] == "FAIL"
    assert "WIRE" not in rows(result)
    assert result["frame"]["engineering"]["WIRE"]["sites"]


def test_a_missing_warning_subject_holds_only_that_observation(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(
        tmp_path,
        "python",
        {PAGE: "pass\n"},
        rules=[
            rule("C", "no_component_cycles"),
            rule("W", "complete_assignment", effect="warn", source="app.missing"),
        ],
    )
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    result = verdict(release_core, root)
    assert result["status"] == "PASS", rows(result)
    group = result["frame"]["engineering"]["W"]
    assert not group["complete"] and group["holds"] and not group["sites"]


def test_structural_observations_cannot_supply_a_missing_rule(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, "python", {PAGE: "def parse(x): return x == 'ready'\n"})
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    result = verdict(release_core, root)
    assert result["status"] == "UNKNOWN"
    assert result["frame"]["engineering"][LITERALS]["sites"]


def test_structural_mode_keeps_automatic_signature_conformity(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, "python", {PAGE: "LIMIT = 'three'\n"})
    constant = {"name": "LIMIT", "binding": "app.page:LIMIT", "type": "integer"}
    edit_json(
        root,
        ".archkeel.json",
        lambda doc: doc.update(contract_mode="structural", constants=[constant]),
    )
    result = verdict(release_core, root)
    assert rows(result)["S8-CONFORMITY"] == result["status"] == "FAIL"
    assert "S8-CONFORMITY" not in result["frame"]["engineering"]
    warning = rule("TYPES", "signature_conformity", effect="warn")
    edit_json(root, ".archkeel.json", lambda doc: doc.setdefault("rules", []).append(warning))
    after = verdict(release_core, root)
    assert after["status"] == "FAIL" and rows(after) == rows(result)
    assert after["frame"]["engineering"]["TYPES"]["sites"]


def test_signature_warning_cannot_expand_the_default(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, "python", {PAGE: "LIMIT = 3\n"})
    constant = {"name": "LIMIT", "binding": "app.page:LIMIT", "type": "integer"}
    opaque = {"name": "Absent", "kind": "opaque", "binding": "app.page:Absent"}
    edit_json(root, ".archkeel.json", lambda doc: doc.update(constants=[constant], types=[opaque]))
    before = verdict(release_core, root)
    warning = rule("TYPES", "signature_conformity", effect="warn")
    edit_json(root, ".archkeel.json", lambda doc: doc.setdefault("rules", []).append(warning))
    after = verdict(release_core, root)
    assert after["status"] == before["status"] == "PASS"
    assert rows(after) == rows(before)
    assert after["frame"]["engineering"]["TYPES"]["sites"]


def test_structural_publication_does_not_oblige_a_consumer(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import read\n",
        "def read(x): return x\ndef reset(): pass\n",
        provider_ops(("read", None), ("reset", None)),
        req(["api.read"]),
    )
    assert verdict(release_core, root)["status"] == "UNKNOWN"
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    allowed = verdict(release_core, root)
    assert allowed["status"] == "PASS"
    (note,) = allowed["frame"]["notes"]
    assert note["code"] == "interface.usage_unknown" and "api:reset" in note["text"]
    (root / "src/app/consumer/use.py").write_text("from app.provider.api import read, reset\n")
    commit_tree(root)
    denied = verdict(release_core, root)
    assert rows(denied)["REQUIRES"] == "FAIL" and rows(denied)["PRIVATE"] == "PASS"


def test_unbounded_writer_holds_the_inventory_without_a_proven_violation(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import read\n",
        "def read(x):\n    class Local: pass\n    tmp = Local()\n"
        "    tmp.seen = True\n    return x\n",
        provider_ops(("read", None)),
        req(["api"]),
    )
    assert rows(verdict(release_core, root))["WINDOWS-ACCEPTED"] == "FAIL"
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="structural"))
    result = verdict(release_core, root)
    assert result["status"] == rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
    frame = result["frame"]
    (site,) = frame["verification"]["windows"]
    assert site["open"] and site["locations"][0]["line"] == 4
    assert site["id"] in frame["rule_holds"]["WINDOWS-ACCEPTED"][0]["gap_ids"]
    assert not frame["verification"]["findings"]


def test_static_structure_checks_ports_and_keeps_runtime_observations(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import read\n",
        "def read(x):\n    class Local: pass\n    tmp = Local()\n"
        "    tmp.seen = True\n    return x\ndef reset(): pass\n",
        provider_ops(("read", None), ("reset", None)),
        req(["api.read"]),
    )
    edit_json(root, ".archkeel.json", lambda doc: doc.update(contract_mode="static_structure"))
    allowed = verdict(release_core, root)
    assert allowed["status"] == "PASS"
    frame = allowed["frame"]
    (site,) = frame["verification"]["windows"]
    assert frame["verification"]["contract_mode"] == "static_structure"
    assert site["open"]
    assert site["id"] in frame["window_inventory"]["WINDOWS-ACCEPTED"]["observations"]
    source = next(p for p in root.rglob("*.py") if "import read" in p.read_text())
    source.write_text("from app.provider.api import reset\n")
    commit_tree(root)
    denied = verdict(release_core, root)
    assert rows(denied)["REQUIRES"] == "FAIL"
    assert denied["frame"]["verification"]["findings"][0]["cause"] == "missing dependency port"


def test_static_structure_requires_a_rule_and_honors_an_explicit_signature(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, "python", {PAGE: "LIMIT = 'three'\n"})
    constant = {"name": "LIMIT", "binding": "app.page:LIMIT", "type": "integer"}
    edit_json(
        root,
        ".archkeel.json",
        lambda doc: doc.update(contract_mode="static_structure", constants=[constant]),
    )
    assert verdict(release_core, root)["status"] == "UNKNOWN"
    edit_json(
        root,
        ".archkeel.json",
        lambda doc: doc.update(rules=[rule("TYPES", "signature_conformity")]),
    )
    assert rows(verdict(release_core, root))["TYPES"] == "FAIL"
