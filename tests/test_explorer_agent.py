# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The story agent can select only bounded, checked snapshot facts."""

import json
import sqlite3
from contextlib import nullcontext
from pathlib import Path

import pytest
from test_explorer_identity import _store

from archkeel.explorer.stories import agent as explorer_agent


def test_facts_find_prompt_and_follow_calls(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, native_schema: str
) -> None:
    db = sqlite3.connect(":memory:")
    _store(db, native_schema, root=tmp_path)
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?,'{}')",
        [
            ("mod", "demo", "module", "system"),
            ("a", "demo.order", "function", "mod"),
            ("b", "demo.pay", "function", "mod"),
            ("c", "demo.save", "function", "mod"),
        ],
    )
    for source, target in (("a", "b"), ("b", "c")):
        body = {
            "id": source,
            "source": source,
            "target": target,
            "expression": target,
            "resolution": "resolved",
            "secret": "must not leave",
        }
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) VALUES (?,?,?,?,?,?)",
            (source, source, target, "call", "resolved", json.dumps(body)),
        )
    monkeypatch.setattr(explorer_agent, "open_snapshot", lambda path: nullcontext(db))
    _, nodes, calls = explorer_agent._facts(tmp_path, tmp_path / "snap", "", "Explain order")
    assert nodes == ["demo.order", "demo.pay", "demo.save"]
    assert [(c["source_name"], c["target_name"]) for c in calls] == [
        ("demo.order", "demo.pay"),
        ("demo.pay", "demo.save"),
    ]
    assert all("secret" not in call for call in calls)
    _, nodes, _ = explorer_agent._facts(tmp_path, tmp_path / "snap", "mod", "ignored")
    assert len(nodes) == 3


def test_candidate_is_validated_before_save(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    identity = {"source_digest": "s", "contract_digest": "c"}
    monkeypatch.setattr(explorer_agent, "_facts", lambda *args: (identity, ["demo.run"], []))
    monkeypatch.setattr(
        explorer_agent,
        "ask_story_model",
        lambda prompt, root: {"title": "Run", "steps": [{"node": "demo.run", "note": "Entry"}]},
    )
    saved = []
    monkeypatch.setattr(
        explorer_agent, "save_story", lambda root, snap, spec: saved.append(spec) or {"id": "saved"}
    )
    confirms = []
    assert explorer_agent.create_story(
        tmp_path, tmp_path / "snap", "Explain run", confirm=lambda: confirms.append(1)
    ) == {"id": "saved"}
    assert confirms == [1] and saved[0]["nodes"] == ["demo.run"]
    monkeypatch.setattr(
        explorer_agent,
        "ask_story_model",
        lambda prompt, root: {"title": "Run", "steps": [{"node": "invented", "note": ""}]},
    )
    with pytest.raises(RuntimeError, match="not in the snapshot"):
        explorer_agent.create_story(tmp_path, tmp_path / "snap", "Explain run")
    assert len(saved) == 1


def test_template_rejects_symlink(tmp_path: Path) -> None:
    (tmp_path / ".archkeel").symlink_to(tmp_path / "elsewhere")
    with pytest.raises(ValueError, match="symbolic link"):
        explorer_agent._template(tmp_path)


@pytest.mark.parametrize("transport_fails", [False, True])
def test_mcp_registers_story_storage_and_holds_session_lease(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, transport_fails: bool, native_schema: str
) -> None:
    import sys

    from mcp_recording import record_server

    from archkeel.explorer.mcp import server as explorer_mcp
    from archkeel.explorer.snapshot import store

    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _store(db, native_schema, root=tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?, '{}')",
            [
                ("component:shell", "shell", "component", "system"),
                ("module:display", "display", "module", "component:shell"),
                ("module:other_display", "other_display", "module", "system"),
            ],
        )

    def during_run() -> None:
        assert registered["overview"]()["snapshot"] == snapshot.stem
        assert registered["stories"]() == [{"id": "one"}]
        assert registered["story_read"]("one") == {"id": "one"}
        assert {"story_save", "contract_edit", "create_story"}.isdisjoint(registered)
        assert registered["map"](view="hierarchy")["view"] == "hierarchy"
        result = registered["search"]("display", parent="component:shell")
        assert [row["id"] for row in result["items"]] == ["module:display"]
        assert result["next_cursor"] is None
        with pytest.raises(sqlite3.OperationalError, match="locked"):
            with store._lock(store._lease(snapshot), exclusive=True):
                pytest.fail("the active session must hold a lease")
        if transport_fails:
            raise RuntimeError("transport failed")

    registered = record_server(monkeypatch, during_run=during_run)
    monkeypatch.setattr(
        sys, "argv", ["archkeel-mcp", "--snapshot", str(snapshot), "--root", str(tmp_path)]
    )
    monkeypatch.setattr(explorer_mcp, "list_stories", lambda root, path: [{"id": "one"}])
    monkeypatch.setattr(explorer_mcp, "read_story", lambda root, path, id: {"id": id})
    if transport_fails:
        with pytest.raises(RuntimeError, match="transport failed"):
            explorer_mcp.main()
    else:
        explorer_mcp.main()
    with store._lock(store._lease(snapshot), exclusive=True):
        assert snapshot.exists()


def test_followup_sends_bounded_context_and_converts_chapters(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    previous = {
        "title": "Earlier",
        "chapters": [{"id": "one", "title": "Start"}],
        "steps": [{"node": "demo.run", "note": "Entry", "evidence": ["secret"]}],
        "coverage": {"details": "secret"},
    }
    monkeypatch.setattr(explorer_agent, "read_story", lambda *args: previous)
    selections = []
    monkeypatch.setattr(
        explorer_agent,
        "_facts",
        lambda root, snapshot, element, prompt: (
            selections.append(element)
            or ({"source_digest": "s", "contract_digest": "c"}, ["demo.run", "demo.next"], [])
        ),
    )

    def ask(prompt: str, root: Path) -> dict[str, object]:
        assert "secret" not in prompt
        assert "in English" in prompt
        return {
            "title": "Follow",
            "steps": [
                {"node": "demo.run", "note": "Entry", "title": "Start", "chapter": "Setup"},
                {"node": "demo.next", "note": "Next", "title": "Execute", "chapter": "Run"},
            ],
        }

    monkeypatch.setattr(explorer_agent, "ask_story_model", ask)
    monkeypatch.setattr(explorer_agent, "save_story", lambda root, path, spec: spec)
    result = explorer_agent.create_story(
        tmp_path, tmp_path / "snapshot", "Continue", story="earlier"
    )
    assert selections == ["demo.run"]
    assert result["story"]["chapters"] == [
        {"id": "chapter-1", "title": "Setup"},
        {"id": "chapter-2", "title": "Run"},
    ]
    assert result["steps"][1]["title"] == "Execute"


def test_model_refuses_codex_inside_repository(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    from archkeel.explorer.stories import story_model

    monkeypatch.setattr(story_model.shutil, "which", lambda name: str(tmp_path / "codex"))
    with pytest.raises(RuntimeError, match="outside the analyzed repository"):
        story_model.ask_story_model("prompt", tmp_path)


def test_model_needs_sign_in(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    from archkeel.explorer.stories import story_model

    monkeypatch.setattr(story_model.shutil, "which", lambda name: str(tmp_path.parent / "codex"))
    monkeypatch.setenv("CODEX_HOME", str(tmp_path / "no-auth"))
    with pytest.raises(RuntimeError, match="sign-in"):
        story_model.ask_story_model("prompt", tmp_path)
