# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression tests for #2770: keep selected dependency evidence distinct in the pair inspector."""

from __future__ import annotations

import json
import os
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store, open_studio, studio
from test_explorer_review_query import make_repo, provider_ops, req, resolve_core_bin

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query.dispatch import query

_CONSUMER_PY = (
    "from app.provider.api import alpha, beta\n"
    "from app.provider.helpers import unrelated\n"
    "\n"
    "def run() -> int:\n"
    "    first = alpha()\n"
    "    second = alpha()\n"
    "    return first + second\n"
)
_PROVIDER_PY = "def alpha() -> int:\n    return 1\n\ndef beta() -> int:\n    return 2\n"
_HELPERS_PY = "def unrelated() -> int:\n    return 3\n"


def _build_pair_fixture(tmp_path: Path, core: Path) -> tuple[Path, Path]:
    root = tmp_path / "repo"
    cache = tmp_path / "cache"
    root.mkdir()
    cache.mkdir()
    make_repo(
        root,
        consumer_py=_CONSUMER_PY,
        provider_api_py=_PROVIDER_PY,
        provider_doc=provider_ops(("alpha", None), ("beta", None)),
        consumer_doc=req(["api.alpha"]),
        extra={"helpers.py": _HELPERS_PY},
    )
    old_xdg = os.environ.get("XDG_CACHE_HOME")
    old_path = os.environ.get("PATH", "")
    os.environ["XDG_CACHE_HOME"] = str(cache)
    os.environ["PATH"] = f"{core.parent}:{old_path}"
    try:
        project = ProjectRoot.of(root, "archkeel.toml")
        snap, _ = publisher._prepare_snapshot(project, core, observed=False)
    finally:
        if old_xdg is None:
            os.environ.pop("XDG_CACHE_HOME", None)
        else:
            os.environ["XDG_CACHE_HOME"] = old_xdg
        os.environ["PATH"] = old_path
    return root, snap


def test_pair_review_query_separates_statements_names_calls_and_grants(tmp_path: Path) -> None:
    core = resolve_core_bin()
    root, snap = _build_pair_fixture(tmp_path, core)
    full = query(
        snap, root, "relationship_review", {"consumer": "consumer", "provider": "provider"}
    )
    counts = full["counts"]
    assert counts["import_statements"] is None
    assert counts["imported_names"] == 3
    assert counts["call_sites"] == 2
    assert counts["declared_grants"] == 1
    assert counts["underlying_sites"] == 5
    assert full["condition_counts"] == {
        "covered": 1,
        "uncovered": 2,
        "planned_unobserved": 0,
        "undecided": 2,
    }
    assert {f["rule"] for f in full["findings"]} == {"PRIVATE", "REQUIRES"}

    # Partial page retains the full unpaged unit counts and cursor.
    partial = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider", "limit": 2},
    )
    assert partial["truncated"] is True
    assert partial["next_cursor"] is not None
    assert len(partial["observed_accesses"]) == 2
    assert partial["counts"]["import_statements"] is None
    assert partial["counts"]["imported_names"] == 3
    assert partial["counts"]["call_sites"] == 2
    assert partial["counts"]["declared_grants"] == 1
    assert partial["counts"]["underlying_sites"] == 5


def test_pair_review_query_keeps_unmeasured_and_missing_location_distinct_from_zero(
    tmp_path: Path, native_schema: str
) -> None:
    target_db = tmp_path / "target.sqlite"
    with sqlite3.connect(target_db) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE snapshot_meta SET artifact_kind='target'")
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:consumer", "consumer"), ("component:provider", "provider")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,source_name,target_name,body) "
            "VALUES ('req-1','component:consumer','component:provider','requires','declared',"
            "'consumer','provider','{}')"
        )
    target_reply = query(
        target_db, tmp_path, "relationship_review", {"consumer": "consumer", "provider": "provider"}
    )
    assert target_reply["counts"]["import_statements"] is None
    assert target_reply["counts"]["imported_names"] is None
    assert target_reply["counts"]["call_sites"] is None
    assert target_reply["counts"]["declared_grants"] == 1

    # Import rows lacking both evidence_id and location cannot prove a statement count.
    noloc_db = tmp_path / "noloc.sqlite"
    with sqlite3.connect(noloc_db) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:consumer", "consumer"), ("component:provider", "provider")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?, 'python','{}')",
            [
                ("module:c", "c", "component:consumer", "c.py"),
                ("module:p", "p", "component:provider", "p.py"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('imp-noloc','module:c','module:p','import_site','local','IMP-1',"
            '\'{"symbol":"alpha"}\')'
        )
    noloc_reply = query(
        noloc_db, tmp_path, "relationship_review", {"consumer": "consumer", "provider": "provider"}
    )
    assert noloc_reply["counts"]["imported_names"] == 1
    assert noloc_reply["counts"]["import_statements"] is None
    assert noloc_reply["counts"]["call_sites"] == 0


def test_unit_counts_exclude_inferred_receiver_fail_closed_mixed_imports_and_count_open_calls(
    tmp_path: Path, native_schema: str
) -> None:
    from archkeel.explorer.review.unit_counts import review_unit_counts

    # 1. inferred_receiver is a receiver-inferred operation use, never a written import.
    rx_db = tmp_path / "rx.sqlite"
    with sqlite3.connect(rx_db) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:consumer", "consumer"), ("component:provider", "provider")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?, 'python','{}')",
            [
                ("module:c", "c", "component:consumer", "c.py"),
                ("module:p", "p", "component:provider", "p.py"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('rx-1','module:c','module:p','inferred_receiver','local','RX-1',"
            '\'{"symbol":"total","evidence_ids":["EVD-RX"]}\')'
        )
    rx_reply = query(
        rx_db, tmp_path, "relationship_review", {"consumer": "consumer", "provider": "provider"}
    )
    assert rx_reply["counts"]["import_statements"] is None
    assert rx_reply["counts"]["imported_names"] == 0
    assert rx_reply["counts"]["call_sites"] == 0

    # 2. Mixed import_site + coarse import fails closed; bool line is rejected.
    mixed = review_unit_counts(
        [
            {"relation_id": "i1", "kind": "import_site", "evidence_id": "EVD-1"},
            {"relation_id": "i2", "kind": "import"},
        ],
        [],
        has_scan=True,
        grant_count=0,
    )
    assert mixed.imported_names is None
    assert mixed.import_statements is None
    bool_line = review_unit_counts(
        [
            {
                "relation_id": "i1",
                "kind": "import_site",
                "locations": [{"path": "a.py", "line": True}],
            }
        ],
        [],
        has_scan=True,
        grant_count=0,
    )
    assert bool_line.imported_names == 1
    assert bool_line.import_statements is None

    # 3. Eval-corroborated open calls count once without counting non-call written_accesses.
    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            "VALUES ('c-open','module:c',NULL,'call','py','unresolved','SITE-OPEN',"
            '\'{"source_module":"c"}\')'
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,role,part,evidence_id) "
            "VALUES ('c-open',0,1,'call','py','E1')"
        )
        open_written = {
            "relation_id": "wa:1",
            "kind": "written_access",
            "part": "py",
            "fact_id": "SITE-OPEN",
            "source_component": "consumer",
            "source_module": "c",
            "evidence_ids": ["E1"],
        }
        non_call_written = {
            "relation_id": "wa:2",
            "kind": "written_access",
            "part": "rust",
            "fact_id": "FIELD-1",
            "source_component": "consumer",
            "source_module": "c",
            "evidence_ids": ["E2"],
        }
        assert (
            review_unit_counts(
                [open_written, non_call_written], [], has_scan=True, grant_count=0, db=db
            ).call_sites
            == 1
        )
        # Coexisting open call + corroborated written_access does not double-count.
        coexisting_call = {
            "relation_id": "c-open",
            "kind": "call",
            "part": "py",
            "fact_id": "SITE-OPEN",
            "source_component": "consumer",
            "evidence_ids": ["E1", "E3"],
        }
        assert (
            review_unit_counts(
                [coexisting_call, open_written], [], has_scan=True, grant_count=0, db=db
            ).call_sites
            == 1
        )


def test_relationship_review_fails_closed_on_uncovered_coarse_imports_alongside_fine_sites(
    tmp_path: Path, native_schema: str
) -> None:
    def seed_components(db: sqlite3.Connection) -> None:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [
                ("component:consumer", "consumer"),
                ("component:provider", "provider"),
                ("component:other", "other"),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?, 'python','{}')",
            [
                ("module:c", "c", "component:consumer", "c.py"),
                ("module:c2", "c2", "component:consumer", "c2.py"),
                ("module:p", "p", "component:provider", "p.py"),
                ("module:p2", "p2", "component:provider", "p2.py"),
                ("module:o", "o", "component:other", "o.py"),
            ],
        )

    pair = {"consumer": "consumer", "provider": "provider"}

    # (a) Coarse import + call without import_site must keep imported_names None (not 0).
    coarse_and_call = tmp_path / "coarse_and_call.sqlite"
    with sqlite3.connect(coarse_and_call) as db:
        seed_components(db)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'function',?,'{}')",
            [("definition:c_run", "c.run", "module:c"), ("definition:p_fn", "p.fn", "module:p")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp:coarse','module:c','module:p','import','resolved','{}')"
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('call:1','definition:c_run','definition:p_fn','call','resolved','SITE-1',"
            '\'{"source_module":"c","expression":"fn"}\')'
        )
    reply_a = query(coarse_and_call, tmp_path, "relationship_review", pair)
    assert reply_a["counts"]["imported_names"] is None
    assert reply_a["counts"]["import_statements"] is None
    assert reply_a["counts"]["call_sites"] == 1

    # (b1) Fine import_site + uncovered coarse import on a second module pair -> None (not 1).
    mixed_pairs = tmp_path / "mixed_pairs.sqlite"
    with sqlite3.connect(mixed_pairs) as db:
        seed_components(db)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('imp:fine','module:c','module:p','import_site','local','IMP-1',"
            '\'{"symbol":"alpha"}\')'
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp:coarse2','module:c2','module:p2','import','resolved','{}')"
        )
    reply_b1 = query(mixed_pairs, tmp_path, "relationship_review", pair)
    assert reply_b1["counts"]["imported_names"] is None

    # (b2) Fine import_site + coarse import on the same module pair lacking rollup proof -> None.
    same_edge = tmp_path / "same_edge_coarse.sqlite"
    with sqlite3.connect(same_edge) as db:
        seed_components(db)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('imp:fine','module:c','module:p','import_site','local','IMP-1',"
            '\'{"symbol":"alpha"}\')'
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp:coarse','module:c','module:p','import','resolved','{}')"
        )
    reply_b2 = query(same_edge, tmp_path, "relationship_review", pair)
    assert reply_b2["counts"]["imported_names"] is None

    # (b3) Out-of-scope coarse import does not taint a covered pair.
    out_of_scope = tmp_path / "out_of_scope_coarse.sqlite"
    with sqlite3.connect(out_of_scope) as db:
        seed_components(db)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('imp:fine','module:c','module:p','import_site','local','IMP-1',"
            '\'{"symbol":"alpha"}\')'
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('imp:rollup','module:c','module:p','import','resolved',1,"
            '\'{"count":1,"facts":[{"id":"IMP-1"}],"facts_truncated":false}\')'
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp:other','module:c','module:o','import','resolved','{}')"
        )
    reply_b3 = query(out_of_scope, tmp_path, "relationship_review", pair)
    assert reply_b3["counts"]["imported_names"] == 1

    # (c) Real ArchKeel fine snapshot stores module_import rollups alongside import_site rows
    # and still publishes the established imported_names count.
    core = resolve_core_bin()
    real_dir = tmp_path / "real"
    real_dir.mkdir()
    root, real_snap = _build_pair_fixture(real_dir, core)
    with sqlite3.connect(real_snap) as db:
        rollup_count = db.execute(
            "SELECT count(*) FROM relation WHERE kind='import' AND source LIKE 'module:%'"
        ).fetchone()[0]
    assert rollup_count >= 2
    real_reply = query(real_snap, root, "relationship_review", pair)
    assert real_reply["counts"]["imported_names"] == 3
    assert real_reply["counts"]["call_sites"] == 2
    assert real_reply["counts"]["import_statements"] is None


def test_relationship_review_multipart_coarse_open_submodule_and_truncated_part_isolation(
    tmp_path: Path, native_schema: str
) -> None:
    pair = {"consumer": "consumer", "provider": "provider"}

    # 1. Multi-part `module@["py","c"] -> module@["py","p"]` coarse import + call -> None (not 0).
    mp_db = tmp_path / "multipart_coarse.sqlite"
    with sqlite3.connect(mp_db) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:consumer", "consumer"), ("component:provider", "provider")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,part,language,body) "
            "VALUES (?,?,'module',?,?,?,'python','{}')",
            [
                ('module@["py","c"]', "c", "component:consumer", "c.py", "py"),
                ('module@["py","p"]', "p", "component:provider", "p.py", "py"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
            "VALUES ('imp:mp','module@[\"py\",\"c\"]','module@[\"py\",\"p\"]','import','py',"
            "'resolved','{}')"
        )
    # Coarse-only multi-part snapshot also keeps imported_names None via shared MODULE_SOURCE_SQL.
    mp_only = query(mp_db, tmp_path, "relationship_review", pair)
    assert mp_only["counts"]["imported_names"] is None
    with sqlite3.connect(mp_db) as db:
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) "
            "VALUES (?,?,'function',?,'py','{}')",
            [
                ('definition@["py","c.run"]', "c.run", 'module@["py","c"]'),
                ('definition@["py","p.fn"]', "p.fn", 'module@["py","p"]'),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            'VALUES (\'call:mp\',\'definition@["py","c.run"]\',\'definition@["py","p.fn"]\','
            "'call','py','resolved','SITE-MP','{\"source_module\":\"c\",\"expression\":\"fn\"}')"
        )
    mp_with_call = query(mp_db, tmp_path, "relationship_review", pair)
    assert mp_with_call["counts"]["imported_names"] is None
    assert mp_with_call["counts"]["call_sites"] == 1

    # 2. Real archkeel-core snapshot with dotted external submodule import (`urllib3.util`)
    # publishes imported_names == 3 across consumer, outbound component, and system scopes.
    core = resolve_core_bin()
    ext_root = tmp_path / "ext_repo"
    ext_cache = tmp_path / "ext_cache"
    ext_root.mkdir()
    ext_cache.mkdir()
    make_repo(
        ext_root,
        consumer_py=(
            "import os\n"
            "from urllib3.util import Retry\n"
            "from app.provider.api import alpha\n"
            "\n"
            "def run() -> int:\n"
            "    return alpha()\n"
        ),
        provider_api_py=_PROVIDER_PY,
        provider_doc=provider_ops(("alpha", None)),
        consumer_doc=req(["api.alpha"]),
    )
    old_xdg = os.environ.get("XDG_CACHE_HOME")
    old_path = os.environ.get("PATH", "")
    os.environ["XDG_CACHE_HOME"] = str(ext_cache)
    os.environ["PATH"] = f"{core.parent}:{old_path}"
    try:
        ext_snap, _ = publisher._prepare_snapshot(
            ProjectRoot.of(ext_root, "archkeel.toml"), core, observed=False
        )
    finally:
        if old_xdg is None:
            os.environ.pop("XDG_CACHE_HOME", None)
        else:
            os.environ["XDG_CACHE_HOME"] = old_xdg
        os.environ["PATH"] = old_path
    for scope_args in (
        {"consumer": "consumer"},
        {"component": "consumer", "direction": "out"},
        {},
    ):
        ext_reply = query(ext_snap, ext_root, "relationship_review", scope_args)
        assert ext_reply["counts"]["imported_names"] == 3, scope_args
    assert query(ext_snap, ext_root, "relationship_review", pair)["counts"]["imported_names"] == 1

    # 3. `row_part=None` + `facts_truncated=True` cannot borrow fine rows from another part.
    trunc_db = tmp_path / "trunc_cross_part.sqlite"
    with sqlite3.connect(trunc_db) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:consumer", "consumer"), ("component:provider", "provider")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?, 'python','{}')",
            [
                ("module:c", "c", "component:consumer", "c.py"),
                ("module:p", "p", "component:provider", "p.py"),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            "VALUES (?,'module:c','module:p','import_site',?,'local',?,'{}')",
            [(f"imp:a:{i}", "a", f"IMP-A-{i}") for i in range(5)] + [("imp:b:0", "b", "IMP-B-0")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,count,body) "
            "VALUES ('imp:trunc','module:c','module:p','import',NULL,'resolved',6,?)",
            (
                json.dumps(
                    {
                        "count": 6,
                        "facts": [{"id": f"IMP-A-{i}", "part": "a"} for i in range(5)],
                        "facts_truncated": True,
                    }
                ),
            ),
        )
    trunc_reply = query(trunc_db, tmp_path, "relationship_review", pair)
    assert trunc_reply["counts"]["imported_names"] is None

    # Adding the 6th fine row in part "a" proves coverage for part "a" (7 fine rows total).
    with sqlite3.connect(trunc_db) as db:
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            "VALUES ('imp:a:5','module:c','module:p','import_site','a','local','IMP-A-5','{}')"
        )
    assert query(trunc_db, tmp_path, "relationship_review", pair)["counts"]["imported_names"] == 7

    # Truncated open_module rollup always fails closed.
    open_trunc_db = tmp_path / "open_trunc.sqlite"
    with sqlite3.connect(open_trunc_db) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:consumer','consumer','component','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES ('module:c','c','module','component:consumer','c.py','python','{}')"
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES (?,'module:c','open_module:urllib3','import_site','external',?,'{}')",
            [(f"imp:u:{i}", f"IMP-U-{i}") for i in range(6)],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('imp:u:rollup','module:c','open_module:urllib3.util','import','external',6,?)",
            (
                json.dumps(
                    {
                        "count": 6,
                        "facts": [{"id": f"IMP-U-{i}"} for i in range(5)],
                        "facts_truncated": True,
                    }
                ),
            ),
        )
    assert (
        query(open_trunc_db, tmp_path, "relationship_review", {"consumer": "consumer"})["counts"][
            "imported_names"
        ]
        is None
    )


def test_relationship_review_does_not_double_count_open_call_missing_evidence_ids(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "open_call_no_eids.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO rule_verdict(id,kind,status,body_json) "
            "VALUES ('REQUIRES','complete_requires','PASS','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:consumer", "consumer"), ("component:provider", "provider")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,part,language,body) "
            "VALUES (?,?,'module',?,?,?,'python','{}')",
            [
                ("module:c", "c", "component:consumer", "c.py", "py"),
                ("module:p", "p", "component:provider", "p.py", "py"),
            ],
        )
        # Single open call with no evidence_ids and no relation_evidence row, coexisting with
        # its Eval written_access carrying E1.
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            "VALUES ('call:open1','module:c',NULL,'call','py','unresolved','SITE-OPEN-1',"
            '\'{"source_module":"c"}\')'
        )
        db.execute(
            "INSERT INTO access_conformance(rule,source_component,target_component,verdict,"
            "fact_id,observed_binding,evidence_json) VALUES "
            "('REQUIRES','consumer','provider','covered','SITE-OPEN-1','p:run',?)",
            (json.dumps({"part": "py", "source": "c", "evidence": ["E1"]}),),
        )
    one_call = query(snap, tmp_path, "relationship_review", {"consumer": "consumer"})
    assert {site["kind"] for site in one_call["observed_accesses"]} == {"call", "written_access"}
    assert one_call["counts"]["call_sites"] == 1

    # Control: a second distinct corroborated open call (replaced by written_access) counts as 2.
    with sqlite3.connect(snap) as db:
        db.execute(
            "INSERT INTO source_file(file_id,path,digest,status) VALUES (1,'c.py','abc','ok')"
        )
        db.execute("INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,'ref:1',1,10)")
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            "VALUES ('call:open2','module:c',NULL,'call','py','unresolved','SITE-OPEN-2',"
            '\'{"source_module":"c"}\')'
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,role,part,evidence_id) "
            "VALUES ('call:open2',0,1,'call','py','E2')"
        )
        db.execute(
            "INSERT INTO access_conformance(rule,source_component,target_component,verdict,"
            "fact_id,observed_binding,evidence_json) VALUES "
            "('REQUIRES','consumer','provider','covered','SITE-OPEN-2','p:other',?)",
            (json.dumps({"part": "py", "source": "c", "evidence": ["E2"]}),),
        )
    two_calls = query(snap, tmp_path, "relationship_review", {"consumer": "consumer"})
    assert two_calls["counts"]["call_sites"] == 2


@pytest.mark.usefixtures("studio_assets")
def test_pair_inspector_leads_with_selected_evidence_and_matches_query_identities(
    tmp_path: Path,
) -> None:
    core = resolve_core_bin()
    root, snap = _build_pair_fixture(tmp_path, core)
    map_page = query(snap, root, "map", {"parent": "component:app", "view": "components"})
    imp_edge = next(e for e in map_page["edges"] if e["kind"] == "import_site")
    call_edge = next(e for e in map_page["edges"] if e["kind"] == "call")
    imp_agg = query(snap, root, "relations", {"aggregate": imp_edge["aggregate_id"], "limit": 50})
    call_agg = query(snap, root, "relations", {"aggregate": call_edge["aggregate_id"], "limit": 50})
    review_reply = query(
        snap, root, "relationship_review", {"consumer": "consumer", "provider": "provider"}
    )

    with studio(root, snap, width=1440, height=900) as (page, url):
        open_studio(page, url)
        app_btn = '[data-id="component:app"] button'
        page.wait(f"document.querySelector({json.dumps(app_btn)}) !== null", timeout=15)
        page.evaluate(
            f"document.querySelector({json.dumps(app_btn)})"
            ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"
        )
        page.wait("document.querySelector('[data-id=\"component:consumer\"]') !== null", timeout=15)

        # 1. Select the import_site edge in Imports facet.
        page.facet("imports")
        page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=15)
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', {bubbles: true}))"
        )
        page.wait("document.querySelector('[aria-label=\"Published relationship\"]') !== null")
        page.evaluate(
            '[...document.querySelectorAll(\'[aria-label="Published relationship"]'
            " button[data-relation-id]')]"
            ".find(b => b.innerText.includes('import_site')).click()"
        )
        sel = "#selection-details .inspector-selected-evidence"
        broader = "#selection-details [data-broader-context='true']"
        page.wait(
            f"document.querySelector({json.dumps(sel)}) !== null && "
            f"document.querySelector({json.dumps(broader)}) !== null && "
            f"document.querySelectorAll({json.dumps(sel + ' .inspector-relation')}).length === 3",
            timeout=15,
        )
        # Selected evidence must precede Broader pair context in DOM order.
        assert page.evaluate(
            f"(document.querySelector({json.dumps(sel)})"
            f".compareDocumentPosition(document.querySelector({json.dumps(broader)}))"
            " & Node.DOCUMENT_POSITION_FOLLOWING) !== 0"
        )
        imp_selected_text = page.evaluate(f"document.querySelector({json.dumps(sel)}).innerText")
        assert "consumer → provider" in imp_selected_text
        assert "3 imported names" in imp_selected_text
        assert "3 imported names loaded (3 total)" in imp_selected_text
        assert "across" not in imp_selected_text
        for name in ("alpha", "beta", "unrelated"):
            assert name in imp_selected_text
        rendered_imp_ids = page.evaluate(
            f"[...document.querySelectorAll({json.dumps(sel + ' .inspector-relation')})]"
            ".map(el => el.dataset.relationId)"
        )
        assert set(rendered_imp_ids) == {item["id"] for item in imp_agg["items"]}

        # Open an exact source line link from the selected import site.
        rel_row = json.dumps(sel + " .inspector-relation")
        src_btn = json.dumps(sel + " .inspector-source-trigger")
        src_pre = json.dumps(sel + " .source pre")
        page.evaluate(f"document.querySelector({rel_row}).open = true")
        page.wait(f"document.querySelector({src_btn}) !== null")
        page.evaluate(f"document.querySelector({src_btn}).click()")
        page.wait(f"document.querySelector({src_pre}) !== null", timeout=10)

        # 2. Switch to Calls facet and select the call edge.
        page.facet("calls")
        page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=15)
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', {bubbles: true}))"
        )
        page.wait("document.querySelector('[aria-label=\"Published relationship\"]') !== null")
        page.evaluate(
            'document.querySelector(\'[aria-label="Published relationship"]'
            " button[data-relation-id]').click()"
        )
        page.wait(
            f"document.querySelector({json.dumps(sel)})?.dataset.selectedKind === 'call' && "
            f"document.querySelectorAll({json.dumps(sel + ' .inspector-relation')}).length === 2",
            timeout=15,
        )
        assert page.evaluate(
            f"(document.querySelector({json.dumps(sel)})"
            f".compareDocumentPosition(document.querySelector({json.dumps(broader)}))"
            " & Node.DOCUMENT_POSITION_FOLLOWING) !== 0"
        )
        call_selected_text = page.evaluate(f"document.querySelector({json.dumps(sel)}).innerText")
        assert "consumer → provider" in call_selected_text
        assert "2 call sites" in call_selected_text
        assert "src/app/consumer/use.py:5" in call_selected_text
        assert "src/app/consumer/use.py:6" in call_selected_text
        # Selected call evidence must not present imports as its explanation.
        assert "import_site" not in call_selected_text
        assert "unrelated" not in call_selected_text
        rendered_call_ids = page.evaluate(
            f"[...document.querySelectorAll({json.dumps(sel + ' .inspector-relation')})]"
            ".map(el => el.dataset.relationId)"
        )
        assert set(rendered_call_ids) == {item["id"] for item in call_agg["items"]}

        # Broader pair context shows separate counts, Eval findings and matching published IDs.
        broader_text = page.evaluate(f"document.querySelector({json.dumps(broader)}).innerText")
        assert "Broader pair context" in broader_text
        assert "Import statements\nnot measured" in broader_text
        assert "Import statements\n0" not in broader_text
        assert "Imported names\n3" in broader_text
        assert "Call sites\n2" in broader_text
        assert "Declared grants\n1" in broader_text
        assert "Canonical Eval findings (3)" in broader_text
        rendered_review_ids = page.evaluate(
            f"[...document.querySelectorAll({json.dumps(broader + ' [data-published-id]')})]"
            ".map(el => el.dataset.publishedId)"
        )
        assert set(rendered_review_ids) == {
            site["relation_id"] for site in review_reply["observed_accesses"]
        }

        # 3. Return path: switching back to Imports updates selected evidence without stale calls.
        page.facet("imports")
        page.wait(
            f"document.querySelector({json.dumps(sel)})?.dataset.selectedKind !== 'call'",
            timeout=10,
        )

        # 4. Whiteboard local kind toggle while workspace activeFacet stays "imports":
        # selecting the call edge must keep it selected (never overwritten by imports).
        calls_btn = 'button[data-filter-kind="calls"]'
        imports_btn = 'button[data-filter-kind="imports"]'
        page.evaluate(f"document.querySelector({json.dumps(calls_btn)}).click()")
        page.wait(
            f"document.querySelector({json.dumps(calls_btn)})"
            "?.getAttribute('aria-pressed') === 'true'",
            timeout=10,
        )
        page.evaluate(f"document.querySelector({json.dumps(imports_btn)}).click()")
        page.wait(
            f"document.querySelector({json.dumps(imports_btn)})"
            "?.getAttribute('aria-pressed') === 'false'",
            timeout=10,
        )
        page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=15)
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', {bubbles: true}))"
        )
        page.wait("document.querySelector('[aria-label=\"Published relationship\"]') !== null")
        page.evaluate(
            'document.querySelector(\'[aria-label="Published relationship"]'
            " button[data-relation-id]').click()"
        )
        page.wait(
            f"document.querySelector({json.dumps(sel)})?.dataset.selectedKind === 'call'",
            timeout=10,
        )
        local_call_text = page.evaluate(f"document.querySelector({json.dumps(sel)}).innerText")
        assert "2 call sites" in local_call_text
        assert "import_site" not in local_call_text


@pytest.mark.usefixtures("studio_assets")
def test_pair_inspector_handles_unresolved_target_partial_coverage_and_partial_page(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "edge_cases.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("DROP TABLE system_map_edge")
        db.execute("UPDATE verification_summary SET complete=0, truncated=1")
        db.execute(
            "INSERT INTO coverage_part(part,language,files_indexed,state_source,"
            "state_windows,state_source_calls,calls_count,imports_count,symbols_count) "
            "VALUES ('','python',3,'complete','complete','partial',1,55,1)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [
                ("component:consumer", "consumer"),
                ("component:provider", "provider"),
                ("component:quiet", "quiet"),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?, 'python','{}')",
            [
                ("module:c", "c", "component:consumer", "c.py"),
                ("module:p", "p", "component:provider", "p.py"),
                ("module:q", "q", "component:quiet", "q.py"),
            ],
        )
        # Unresolved call without a target or location (must stay visible without HTTP 400).
        cols = "id,source,target,kind,resolution,fact_id,source_name,target_name,body"
        db.execute(
            f"INSERT INTO relation({cols}) "
            "VALUES ('call:unres','module:c',NULL,'call','unresolved','SITE-U','c','dynamic.fn',"
            '\'{"expression":"dynamic()","reason":"Dynamic receiver"}\')'
        )
        # 55 import_sites between consumer and provider so limit=50 yields a partial page.
        db.executemany(
            f"INSERT INTO relation({cols}) "
            "VALUES (?,'module:c','module:p','import_site','local',?,'c','p',?)",
            [
                (
                    f"imp:site:{i:02d}",
                    f"IMP-{i:02d}",
                    json.dumps({"symbol": f"sym_{i:02d}", "evidence_ids": [f"EVD-{i:02d}"]}),
                )
                for i in range(55)
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,source_name,target_name,body) "
            "VALUES ('req:quiet','component:consumer','component:quiet','requires','declared',"
            "'consumer','quiet','{}')"
        )

    with studio(tmp_path, snap, width=1440, height=900) as (page, url):
        open_studio(page, url)
        # 1. Select the unresolved call from UndrawnEvidence in Calls facet.
        page.facet("calls")
        ev_list = "details.ak-evidence-list"
        unres_btn = 'details.ak-evidence-list button[data-relation-id="call:unres"]'
        page.wait(f"document.querySelector({json.dumps(ev_list)}) !== null", timeout=15)
        page.evaluate(f"document.querySelector({json.dumps(ev_list)}).open = true")
        page.wait(f"document.querySelector({json.dumps(unres_btn)}) !== null", timeout=15)
        page.evaluate(f"document.querySelector({json.dumps(unres_btn)}).click()")
        sel = "#selection-details .inspector-selected-evidence"
        broader = "#selection-details [data-broader-context='true']"
        page.wait(
            f"document.querySelector({json.dumps(sel + ' .inspector-relation')}) !== null && "
            f"document.querySelector({json.dumps(broader)}) !== null",
            timeout=15,
        )
        page.evaluate(
            f"document.querySelector({json.dumps(sel + ' .inspector-relation')}).open = true"
        )
        unres_text = page.evaluate("document.querySelector('#selection-details').innerText")
        assert "Unresolved target" in unres_text
        assert "Broader consumer context" in unres_text
        assert "Dynamic receiver" in unres_text
        assert "Site location not published" in unres_text
        assert "unknown provider" not in unres_text.lower()

        # 2. Select the 55-site consumer -> provider import edge: partial page & partial coverage.
        page.facet("imports")
        page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=15)
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', {bubbles: true}))"
        )
        page.wait("document.querySelector('[aria-label=\"Published relationship\"]') !== null")
        page.evaluate(
            'document.querySelector(\'[aria-label="Published relationship"]'
            " button[data-relation-id]').click()"
        )
        cov_sel = json.dumps('#selection-details [data-review-coverage="partial"]')
        page.wait(f"document.querySelector({cov_sel}) !== null", timeout=15)
        agg_sel = json.dumps(sel + " [data-aggregate-summary]")
        agg_summary = page.evaluate(f"document.querySelector({agg_sel})?.innerText ?? ''")
        assert agg_summary == "50 imported names loaded (55 total) · partial page"
        partial_text = page.evaluate("document.querySelector('#selection-details').innerText")
        assert "Partial coverage" in partial_text
        assert "partial page" in partial_text.lower()
        assert "Imported names\n55" in partial_text
        assert "Show more relations" in partial_text
        assert "Load more observed sites" in partial_text
        obs_sel = '#selection-details [data-review-section="observed-accesses"] > ul > li'
        before_count = page.evaluate(f"document.querySelectorAll({json.dumps(obs_sel)}).length")
        assert 0 < before_count < 55
        page.evaluate(
            "[...document.querySelectorAll('#selection-details button')]"
            ".find(b => b.textContent === 'Load more observed sites').click()"
        )
        page.wait(
            f"document.querySelectorAll({json.dumps(obs_sel)}).length > {before_count}",
            timeout=15,
        )

        # 3. Select consumer -> quiet declared grant: zero matching records under partial coverage.
        page.facet("declared")
        page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=15)
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', {bubbles: true}))"
        )
        page.wait("document.querySelector('[aria-label=\"Published relationship\"]') !== null")
        page.evaluate(
            'document.querySelector(\'[aria-label="Published relationship"]'
            " button[data-relation-id]').click()"
        )
        page.wait(
            "document.querySelector('.inspector-review-endpoints[data-provider=quiet]') !== null",
            timeout=15,
        )
        quiet_text = page.evaluate("document.querySelector('#selection-details').innerText")
        assert "Declared grants\n1" in quiet_text
        assert "coverage is partial, so absence is not proven" in quiet_text
