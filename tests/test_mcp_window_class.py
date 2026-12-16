# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the complete Python receiver-write proposal through the MCP tools."""

import hashlib
import json
from contextlib import ExitStack
from pathlib import Path

import pytest
from test_explorer_mcp_workflow import _git, _make_live_repo, _ToolRegistry

from archkeel.exchange import core_binary, core_contract
from archkeel.explorer.mcp import server as explorer_mcp


def test_propose_only_the_exact_component_class(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    code = "class A:\n    def f(self,x):\n        self.a = x\n        self.b = x\nclass B(A):pass\n"
    for component in ("a", "b"):
        (root / f"src/app/{component}/__init__.py").write_text(code + "def foreign(o): o.x = 1\n")
    _git(root, "commit", "-am", "Add receiver and foreign writes.")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    monkeypatch.setattr(core_contract, "locate_core", lambda: release_core)
    with ExitStack() as lease:
        active, project, fingerprint = explorer_mcp._live_session(root, None, False, lease)
        server = _ToolRegistry()
        explorer_mcp._verdict_tools(server, active, project, fingerprint)
        explorer_mcp._contract_tools(server, project, mode=active.mode)
        windows = server.tools["windows"]
        first = windows(component="a", draft_own_state=True, limit=1)
        assert first["status"] == "proposal_only" and first["authorized"] is False
        assert first["approved_by"] == first["rationale"] == ""
        assert first["total"] == 2 and first["truncated"]
        second = windows(component="a", draft_own_state=True, cursor=first["next_cursor"])
        assert not second["truncated"]
        with pytest.raises(ValueError, match="cursor"):
            windows(component="b", draft_own_state=True, cursor=first["next_cursor"])
        site = first["site"]
        assert site["component"] == "a" and site["cause"] == "own_state_not_proven"
        edit = server.tools["contract_edit"]
        revision = server.tools["contract_revision"]()["revision"]
        proposal = {
            "op": "add_window_class",
            "id": "WRITES",
            "premise_id": "P",
            "site": site,
            "rationale": "The receiver keeps this state.",
        }
        assert edit(revision, proposal)["outcome"] == "refused"
        site["sites"].extend(second["site"]["sites"])
        assert edit(revision, proposal | {"approved_by": "agent"})["outcome"] == "refused"
        answer = edit(revision, proposal)
        assert answer["outcome"] == "applied" and not answer["authorized"]
        duplicate = proposal | {"id": "DUP", "premise_id": "P2"}
        assert edit(answer["revision"], duplicate)["outcome"] == "refused"
        overlap = duplicate | {"site": site | {"component": "b"}}
        assert edit(answer["revision"], overlap)["outcome"] == "refused"
        pattern = json.loads((root / ".archkeel.json").read_text())["declarations"][
            "window_patterns"
        ][0]
        assert pattern["approved_by"] == "" and pattern["decided_by"] == "agent"
        digest = pattern.pop("entry_digest")
        assert (
            digest
            == hashlib.sha256(
                json.dumps(pattern, sort_keys=True, separators=(",", ":")).encode()
            ).hexdigest()
        )
        server.tools["rescan"]()
        rows = [item["window"] for item in windows()["items"]]
        assert len(rows) == 6 and all("approval" not in row for row in rows)
        rejected = [row for row in rows if row.get("rejected_approvals")]
        assert len(rejected) == 2
        for row in rejected:
            assert row["component"]["component_id"] == "a"
            assert row["runtime_site"] in site["sites"]
            assert row["rejected_approvals"][0]["reason"] == "human_authorization_missing"

        with (root / "src/app/a/__init__.py").open("a") as source:
            source.write("class C(A):\n    def g(self): self.c = 1\n")
        server.tools["rescan"]()
        changed = windows(component="a")
        assert not changed["truncated"]
        stale = [
            item["window"] for item in changed["items"] if item["window"].get("rejected_approvals")
        ]
        assert len(stale) == 3
        assert all(row["rejected_approvals"][0]["reason"] == "class_changed" for row in stale)

        with (root / "src/app/a/__init__.py").open("a") as source:
            source.write("    def h(self):\n        self.d = 1\n        self.d = 1\n")
        server.tools["rescan"]()
        mixed = windows(component="a", draft_own_state=True, limit=3)
        assert mixed["total"] == 5 and mixed["excluded_total"] == 2
        assert len(mixed["site"]["sites"]) == 3 and not mixed["site"]["excluded"]
        end = windows(component="a", draft_own_state=True, cursor=mixed["next_cursor"])
        assert not end["truncated"] and not end["site"]["sites"]
        first_copy, second_copy = end["site"]["excluded"]
        assert first_copy == second_copy and "ambiguous" not in first_copy
        rows = [item["window"] for item in windows(component="a")["items"]]
        copies = [row for row in rows if row["runtime_site"].get("ambiguous")]
        assert len(copies) == 2
        for row in copies:
            assert "approval" not in row
            assert row["rejected_approvals"][0]["reason"] == "ambiguous_operation"
