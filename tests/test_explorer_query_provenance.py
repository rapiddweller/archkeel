# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer evidence keeps the published origin and its coverage."""

from pathlib import Path

import pytest
from store_fixture import populate, publish_snapshot

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity


@pytest.mark.parametrize(
    ("published", "expected"),
    [([], [1]), (["site-1"], [1]), (["site-1", "site-2"], [1, 2])],
)
def test_import_evidence_uses_only_published_fact_ids(
    tmp_path: Path, published: list[str], expected: list[int]
) -> None:
    (tmp_path / "a.py").write_text("import b\nimport b\nimport b\n")
    imports = [
        {
            "id": f"site-{line}",
            "source_module": "a",
            "target_module": "b",
            "resolution": "local",
            "evidence_class": "FACT",
            "evidence_ids": [str(line)],
        }
        for line in range(1, 4)
    ]
    locations = {str(line): {"path": "a.py", "line": line} for line in range(1, 4)}
    topology = {
        "version": 1,
        "components": [{"id": name, "name": name, "parent": None} for name in ("from", "to")],
        "modules": [
            {"name": "a", "component": "from", "path": "a.py"},
            {"name": "b", "component": "to", "path": "b.py"},
        ],
        "edges": [],
        "component_edges": [
            {
                "id": "edge",
                "source": "from",
                "target": "to",
                "resolution": "resolved",
                "evidence_total": 4,
                "evidence": [locations["1"]],
                "facts": [{"id": fact} for fact in published],
                "facts_truncated": True,
            }
        ],
        "locations": locations,
        "explorer": [{"language": "python", "imports": imports}],
    }
    path = tmp_path / "cache" / "sample.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
    first = query(
        path, tmp_path, "evidence", {"relation": "relation:component_import:edge", "limit": 1}
    )
    assert [row["line"] for row in first["items"]] == [1]
    assert first["evidence_truncated"]
    assert first["relation"]["facts_truncated"]
    assert first["relation"]["evidence"] == first["items"]
    assert (first["total"], first["evidence_total"]) == (len(expected), 4)
    if len(expected) > 1:
        page = query(
            path,
            tmp_path,
            "evidence",
            {"relation": "relation:component_import:edge", "cursor": first["next_cursor"]},
        )
        assert [row["line"] for row in page["items"]] == expected[1:]
        assert page["next_cursor"] is None
    else:
        assert first["next_cursor"] is None


@pytest.mark.parametrize(("complete", "missing"), [(True, False), (False, False), (True, True)])
def test_origin_evidence_uses_frame_ids_and_part(
    tmp_path: Path, complete: bool, missing: bool
) -> None:
    (tmp_path / "a.rs").write_text("a\n" * 7)
    locations = {f"EVD-{line}": {"path": "a.rs", "line": line} for line in range(1, 8)}
    if missing:
        del locations["EVD-7"]
    origins = [
        {
            "id": "SITE-same",
            "part": "one",
            "provenance": "compiler",
            "evidence_ids": ["EVD-1", "EVD-2"],
        },
        *[
            {
                "id": f"SITE-{line}",
                "part": "one",
                "provenance": "compiler",
                "evidence_ids": [f"EVD-{line}"],
            }
            for line in range(3, 8)
        ],
    ]
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [
            {
                "id": "edge",
                "part": "one",
                "source": "a",
                "target": "b",
                "resolution": "resolved",
                "evidence": [dict(locations["EVD-1"], evidence_id="EVD-1")],
                "evidence_total": 7,
                "facts": [{"id": "SITE-same", "part": "one"}],
                "facts_truncated": True,
                "origin_facts": origins,
                "origin_facts_complete": complete,
            }
        ],
        "system_part_ids": ["one", "two"],
        "locations": locations,
    }
    path = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
    first = query(
        path,
        tmp_path,
        "evidence",
        {"relation": 'relation:module_import:["one","edge"]', "limit": 2},
    )
    assert [(row["evidence_id"], row["part"]) for row in first["items"]] == [
        ("EVD-1", "one"),
        ("EVD-2", "one"),
    ]
    assert first["evidence_total"] == 7
    assert first["evidence_truncated"] is (not complete or missing)
    second = query(
        path,
        tmp_path,
        "evidence",
        {"relation": 'relation:module_import:["one","edge"]', "cursor": first["next_cursor"]},
    )
    assert [(row["evidence_id"], row["part"]) for row in second["items"]] == [
        (f"EVD-{line}", "one") for line in range(3, 7 if missing else 8)
    ]
    assert second["next_cursor"] is None


@pytest.mark.parametrize(
    "fields",
    [
        {"origin_facts_complete": True},
        {"origin_facts": None, "origin_facts_complete": True},
        {"origin_facts": []},
        {"origin_facts": [], "origin_facts_complete": None},
        {"origin_facts": "invalid", "origin_facts_complete": True},
        {"origin_facts": [], "origin_facts_complete": "true"},
    ],
)
def test_invalid_origin_fields_never_fall_back(tmp_path: Path, fields: dict) -> None:
    (tmp_path / "a.py").write_text("a\nb\n")
    locations = {"a": {"path": "a.py", "line": 1}, "b": {"path": "a.py", "line": 2}}
    edge = {
        "id": "edge",
        "source": "a",
        "target": "b",
        "resolution": "resolved",
        "evidence": [locations["a"]],
        "evidence_total": 1,
        "facts": [{"id": "site"}],
        **fields,
    }
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [edge],
        "locations": locations,
        "explorer": [
            {
                "imports": [
                    {
                        "id": "site",
                        "source_module": "a",
                        "target_module": "b",
                        "resolution": "local",
                        "evidence_class": "FACT",
                        "evidence_ids": ["b"],
                    }
                ]
            }
        ],
    }
    path = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
    result = query(path, tmp_path, "evidence", {"relation": "relation:module_import:edge"})
    assert [item["line"] for item in result["items"]] == [1]
    assert result["total"] == result["evidence_total"] == 1
    assert result["evidence_truncated"] is True


def test_joined_edges_keep_duplicate_original_ids_separate(tmp_path: Path) -> None:
    (tmp_path / "a.rs").write_text("a\nb\n")
    edges = [
        {
            "id": "EDGE-same",
            "part": part,
            "source": "a",
            "target": "b",
            "resolution": "resolved",
            "evidence": [],
            "evidence_total": 1,
            "origin_facts": [
                {
                    "id": "SITE-same",
                    "part": part,
                    "provenance": "compiler",
                    "evidence_ids": [f"EVD-{line}"],
                }
            ],
            "origin_facts_complete": True,
        }
        for line, part in enumerate(("one", "two"), 1)
    ]
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": edges,
        "system_part_ids": ["one", "two"],
        "locations": {f"EVD-{line}": {"path": "a.rs", "line": line} for line in (1, 2)},
    }
    path = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
    for line, part in enumerate(("one", "two"), 1):
        relation = f'relation:module_import:["{part}","EDGE-same"]'
        result = query(path, tmp_path, "evidence", {"relation": relation})
        assert result["relation"]["edge_id"] == "EDGE-same"
        assert [(item["line"], item["part"]) for item in result["items"]] == [(line, part)]
        assert result["evidence_truncated"] is False
