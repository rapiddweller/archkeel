# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A planned operation needs a unique definition, not an observed reference."""

import json
import sqlite3

import pytest
from test_explorer_review_query import make_repo, provider_ops, req, resolve_core_bin, scan_repo

from archkeel.explorer.map.relations import _has_observed_impl
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint


@pytest.fixture(scope="session")
def core_bin():
    return resolve_core_bin()


@pytest.fixture(scope="session")
def studio_assets():
    pass


@pytest.fixture
def db(native_schema):
    with sqlite3.connect(":memory:") as connection:
        connection.executescript(native_schema)
        connection.execute(
            "INSERT INTO element(id,name,kind,parent,fact_id,body)"
            " VALUES ('module:pkg.mod','pkg.mod','module','component:provider','FILE-1','{}')"
        )
        connection.execute(
            "INSERT INTO element(id,name,kind,parent,body)"
            " VALUES ('component:provider','provider','component','system','{}')"
        )
        yield connection


def definition(db, *, id="DEF-1", module_file=None):
    body = {
        "id": f"definition:{id}",
        "fact_id": id,
        "module": "pkg.mod",
        "module_file": module_file,
        "part": None,
    }
    db.execute(
        "INSERT INTO element(id,name,kind,parent,fact_id,body)"
        " VALUES (?,'pkg.mod.run','function','module:pkg.mod',?,?)",
        (f"definition:{id}", id, json.dumps(body)),
    )


def test_unique_definition_needs_file_identity(db):
    definition(db, module_file={"kind": "observed", "id": "FILE-1"})
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is True


@pytest.mark.parametrize("kind", ["import_site", "inferred_receiver"])
def test_reference_is_not_a_definition(db, kind):
    body = json.dumps({"target_module": "pkg.mod", "symbol": "run"})
    db.execute(
        "INSERT INTO relation(id,source,target,kind,body) VALUES ('rel-1','a','b',?,?)",
        (kind, body),
    )
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is not True


@pytest.mark.parametrize(
    "file",
    [
        None,
        {"kind": "observed", "id": "FILE-other"},
        {"kind": "observed", "id": 42},
        {"kind": "unknown"},
    ],
)
def test_missing_or_unmatched_identity_is_unknown(db, file):
    definition(db, module_file=file)
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is None


def test_ambiguous_definitions_are_unknown(db):
    file = {"kind": "observed", "id": "FILE-1"}
    definition(db, module_file=file)
    definition(db, id="DEF-2", module_file=file)
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is None


@pytest.mark.parametrize("extra_import", [False, True])
def test_real_scan_preserves_planned_import_and_core_verdict(
    tmp_path, core_bin, monkeypatch, extra_import
):
    root = tmp_path / "repo"
    source = "from app.provider.api import planned_op" + (", other" if extra_import else "") + "\n"
    make_repo(
        root,
        source,
        "def other():\n    pass\n",
        provider_ops(("planned_op", "planned")),
        req(["api.planned_op"]),
    )
    snapshot, fingerprint = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = unpack_fingerprint(fingerprint)
    before = query(snapshot, root, "verification", {}, current=current, digests=digests)[
        "verification"
    ]
    review = query(
        snapshot,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    after = query(snapshot, root, "verification", {}, current=current, digests=digests)[
        "verification"
    ]
    assert before == after
    # The written dependency needs an active grant even if the implementation is missing.
    assert before["status"] == "FAIL"
    assert review["findings"]
    assert before["counts"][before["status"]] > 0
    assert review["condition_counts"]["planned_unobserved"] == 1
    assert review["planned_declarations"][0]["binding"] == "app.provider.api:planned_op"
    with sqlite3.connect(snapshot) as connection:
        assert connection.execute(
            "SELECT 1 FROM relation WHERE kind='import_site' "
            "AND json_extract(body,'$.target_module')='app.provider.api' "
            "AND json_extract(body,'$.symbol')='planned_op'"
        ).fetchone()


def test_real_scan_unique_definition(tmp_path, core_bin, monkeypatch):
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import planned_op\n",
        "def planned_op():\n    pass\n",
        provider_ops(("planned_op", "planned")),
        req(["api.planned_op"]),
    )
    snapshot, fingerprint = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = unpack_fingerprint(fingerprint)
    review = query(
        snapshot,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["condition_counts"]["planned_unobserved"] == 0
    assert review["planned_declarations"] == []


def test_other_definition_kind_is_also_ambiguous(db):
    file = {"kind": "observed", "id": "FILE-1"}
    definition(db, module_file=file)
    definition(db, id="DEF-2", module_file=file)
    db.execute("UPDATE element SET kind='class' WHERE id='definition:DEF-2'")
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is None


def test_other_provider_definition_does_not_close_plan(db):
    definition(db, module_file={"kind": "observed", "id": "FILE-1"})
    db.execute("UPDATE element SET parent='component:other' WHERE id='module:pkg.mod'")
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is None


def test_real_reexport_without_definition_binding_stays_planned(tmp_path, core_bin, monkeypatch):
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import planned_op\n",
        "from app.provider.impl import planned_op\n",
        provider_ops(("planned_op", "planned")),
        req(["api.planned_op"]),
        extra={"impl.py": "def planned_op():\n    pass\n"},
    )
    snapshot, fingerprint = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = unpack_fingerprint(fingerprint)
    review = query(
        snapshot,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["condition_counts"]["planned_unobserved"] == 1
    assert review["planned_declarations"][0]["binding"] == "app.provider.api:planned_op"


def test_nested_component_does_not_inherit_owner(db):
    definition(db, module_file={"kind": "observed", "id": "FILE-1"})
    db.execute(
        "INSERT INTO element(id,name,kind,parent,body)"
        " VALUES ('component:other','other','component','component:provider','{}')"
    )
    db.execute("UPDATE element SET parent='component:other' WHERE id='module:pkg.mod'")
    assert _has_observed_impl(db, "pkg.mod:run", "component:provider") is None


def test_other_part_definition_does_not_close_provider_plan(db):
    from archkeel.explorer.map.relations import collect_planned

    module = 'module@["second","pkg.mod"]'
    key = 'definition@["second","DEF-2"]'
    file = {"kind": "observed", "id": "FILE-2"}
    db.execute(
        "INSERT INTO element(id,name,kind,parent,body)"
        " VALUES ('part:second','second','part','system','{}')"
    )
    db.execute(
        "INSERT INTO element(id,name,kind,parent,body)"
        " VALUES ('component:other','other','component','part:second','{}')"
    )
    db.execute(
        "INSERT INTO element(id,name,kind,parent,part,fact_id,body)"
        " VALUES (?,'pkg.mod','module','component:other','second','FILE-2','{}')",
        (module,),
    )
    body = {
        "id": key,
        "fact_id": "DEF-2",
        "module": "pkg.mod",
        "module_file": file,
        "part": "second",
    }
    db.execute(
        "INSERT INTO element(id,name,kind,parent,part,fact_id,body)"
        " VALUES (?,'pkg.mod.run','function',?,'second','DEF-2',?)",
        (key, module, json.dumps(body)),
    )
    components = {"component:provider": {"name": "provider", "planned_public": ["pkg.mod:run"]}}
    planned = collect_planned(db, components, {}, [], "", "provider", "", None, True)
    assert len(planned) == 1
    assert planned[0]["condition"] == "planned_unobserved"
    assert planned[0]["observed_implementation"] is None
