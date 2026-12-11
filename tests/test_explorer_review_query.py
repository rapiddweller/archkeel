# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""End-to-end tests for `relationship_review` covering allowed, uncovered, planned, and target."""

from __future__ import annotations

import json
import os
import subprocess
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path

import pytest

from archkeel.cli import core_binary, core_explorer, core_only, core_target
from archkeel.cli.core_arguments import Options
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_explorer_http import _ROUTES, _ExplorerServer
from archkeel.cli.core_explorer_identity import snapshot_identity
from archkeel.explorer_queries import query
from archkeel.explorer_store import SnapshotIdentity

ROOT = Path(__file__).resolve().parents[1]


@pytest.fixture(scope="session")
def studio_assets() -> None:
    """Allow API-only Explorer tests to run when Studio Node assets are absent in a worktree."""
    if (ROOT / "studio" / "node_modules").exists():
        from tools.studio_ui import assets_are_current

        if assets_are_current():
            return


def resolve_core_bin() -> Path:
    env_core = os.environ.get("ARCHKEEL_CORE_BIN")
    if env_core and Path(env_core).is_file():
        return Path(env_core)
    candidate = ROOT / "native" / "target" / "release" / "archkeel-core"
    if candidate.is_file():
        return candidate
    pytest.skip("archkeel-core binary is not available")


def create_dummy_assets(tmp_path_factory: pytest.TempPathFactory) -> Path:
    assets = tmp_path_factory.mktemp("assets")
    (assets / "api").mkdir(parents=True)
    for filename, _ in _ROUTES.values():
        target = assets / filename
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("", encoding="utf-8")
    return assets


@pytest.fixture(scope="session")
def core_bin() -> Path:
    return resolve_core_bin()


@pytest.fixture(scope="session")
def dummy_assets(tmp_path_factory: pytest.TempPathFactory) -> Path:
    return create_dummy_assets(tmp_path_factory)


def node(cid: str, **extra: object) -> dict[str, object]:
    return {
        "schema": "archkeel-contract-6",
        "id": cid,
        "responsibilities": [f"Own {cid}."],
        **extra,
    }


def provider_ops(*names: tuple[str, str | None]) -> dict[str, object]:
    ops = [
        {"name": n, "binding": f"app.provider.api:{n}", **({"lifecycle": lc} if lc else {})}
        for n, lc in names
    ]
    return node("provider", provides=[{"id": "api", "operations": ops}])


def req(through: list[str], **extra: object) -> dict[str, object]:
    return node(
        "consumer",
        requires=[{"component": "provider", "rationale": "Use ops.", "through": through, **extra}],
    )


def scan_repo(
    root: Path, cache: Path, core: Path, monkeypatch: pytest.MonkeyPatch
) -> tuple[Path, Callable[[], tuple[SnapshotIdentity, dict[str, str]] | None]]:
    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_binary, "locate_core", lambda: core)
    project = ProjectRoot.of(root, "archkeel.toml")
    scan = lambda t: core_only._exchange_scan(  # noqa: E731
        Options(config=t.config, topology=True, explorer=True), t, core, []
    )
    snap, _ = core_explorer._prepare_snapshot(project, core, scan, observed=False)
    return snap, lambda: snapshot_identity(snap, root, core)


def make_repo(
    root: Path,
    consumer_py: str,
    provider_api_py: str,
    provider_doc: dict[str, object],
    consumer_doc: dict[str, object],
    *,
    extra: dict[str, str] | None = None,
) -> None:
    (root / "src" / "app" / "consumer").mkdir(parents=True)
    (root / "src" / "app" / "provider").mkdir(parents=True)
    (root / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "consumer" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "consumer" / "use.py").write_text(consumer_py, encoding="utf-8")
    (root / "src" / "app" / "provider" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "provider" / "api.py").write_text(provider_api_py, encoding="utf-8")
    for rel, text in (extra or {}).items():
        path = root / "src" / "app" / "provider" / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
    )
    rules = [
        {
            "id": "REQUIRES",
            "kind": "complete_requires",
            "include_type_checking": False,
            "rationale": "Only granted operations.",
            "decided_by": "architect",
            "provenance": ["AD-1.md"],
        },
        {
            "id": "PRIVATE",
            "kind": "interface_boundary",
            "rationale": "Only provides.",
            "decided_by": "architect",
            "provenance": ["AD-1.md"],
        },
    ]
    (root / ".archkeel.json").write_text(json.dumps(node("app", rules=rules)), encoding="utf-8")
    (root / "src" / "app" / "provider" / ".archkeel.json").write_text(
        json.dumps(provider_doc), encoding="utf-8"
    )
    (root / "src" / "app" / "consumer" / ".archkeel.json").write_text(
        json.dumps(consumer_doc), encoding="utf-8"
    )
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "Test",
        "GIT_AUTHOR_EMAIL": "t@t",
        "GIT_COMMITTER_NAME": "Test",
        "GIT_COMMITTER_EMAIL": "t@t",
    }
    subprocess.run(["git", "init", "-q"], cwd=root, check=True, env=env)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True, env=env)
    subprocess.run(["git", "commit", "-qm", "init"], cwd=root, check=True, env=env)


def test_allowed_operation_returns_covered_with_declaration_and_source_evidence(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "allowed"
    make_repo(
        root,
        "from app.provider.api import allowed_op\ndef run() -> int:\n    return allowed_op()\n",
        "def allowed_op() -> int:\n    return 1\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["snapshot_id"] == snap.stem and review["verification_mode"] == "verification"
    assert review["verification_evidence_present"] is True
    assert review["missing_verification_evidence"] is None
    assert review["input_freshness"] == "fresh" and review["stored_integrity"] == "not_verified"
    assert len(review["evaluated_contract_revision"]) == 64
    assert review["live_contract_revision"] == review["evaluated_contract_revision"]
    assert len(review["source_commit"]) == 40 and len(review["source_digest"]) == 64
    assert review["findings"] == [] and review["unresolved_sites"] == []
    assert review["known_targets"] == ["app.provider.api"]
    covered = [s for s in review["observed_accesses"] if s["condition"] == "covered"]
    assert len(covered) >= 1
    assert all(s["contract_declaration"] == "component:consumer#requires.provider" for s in covered)
    assert all(s["granted_operation"] == "api.allowed_op" for s in covered)
    assert all(s["evidence_id"] and s["locations"] for s in covered)
    assert review["condition_counts"]["uncovered"] == 0
    assert review["counts"]["unresolved_sites"] == 0


def test_allowed_grant_plus_uncovered_member_shows_both_and_preserves_eval_findings(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "mixed"
    make_repo(
        root,
        "from app.provider.api import allowed_op, forbidden_op\n"
        "def run() -> int:\n    return allowed_op() + forbidden_op()\n",
        "def allowed_op() -> int:\n    return 1\n\ndef forbidden_op() -> int:\n    return 2\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    sites = review["observed_accesses"]
    for kind, condition in (("import_site", "covered"), ("call", "undecided")):
        allowed = [s for s in sites if s["symbol"] == "allowed_op" and s["kind"] == kind]
        assert allowed and all(s["condition"] == condition for s in allowed)
        assert all(s["fact_id"] and s["evidence_id"] and s["locations"] for s in allowed)
    forbidden = [s for s in sites if s["symbol"] == "forbidden_op"]
    assert {s["kind"] for s in forbidden} == {"import_site", "call"}
    assert all(s["condition"] == "uncovered" for s in forbidden)
    uncovered = [s for s in review["observed_accesses"] if s["condition"] == "uncovered"]
    assert uncovered and all(s["finding_ids"] and s["causes"] and s["locations"] for s in uncovered)
    canonical = query(snap, root, "findings", {}, current=current, digests=digests)
    assert {f["id"] for f in review["findings"]} == {f["id"] for f in canonical["items"]}
    assert all("edge_verdict" not in s for s in review["observed_accesses"])


def test_planned_operation_and_indirect_migration_candidate_without_invented_equivalence(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "planned"
    prov = node(
        "provider",
        provides=[
            {
                "id": "source-lifecycle",
                "operations": [
                    {
                        "name": "for_include",
                        "binding": "app.provider.lifecycle:for_include",
                        "lifecycle": "planned",
                    }
                ],
            }
        ],
    )
    cons = node(
        "consumer",
        requires=[
            {
                "component": "provider",
                "rationale": "Migrate legacy_memo to source-lifecycle.for_include(memo).",
                "through": ["source-lifecycle.for_include"],
                "lifecycle": "planned",
            }
        ],
    )
    make_repo(
        root,
        (
            "from app.provider.internal_memo import legacy_memo\n"
            "def run() -> int:\n    return legacy_memo()\n"
        ),
        "def other() -> int:\n    return 0\n",
        prov,
        cons,
        extra={
            "internal_memo.py": "def legacy_memo() -> int:\n    return 1\n",
            "lifecycle.py": "def placeholder() -> int:\n    return 2\n",
        },
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    plan = review["planned_declarations"][0]
    assert plan["condition"] == "planned_unobserved"
    assert plan["observed_implementation"] is False
    assert plan["absence_is_not_proof_of_absence"] is True
    assert "absence of observation is not absence" in plan["note"].lower()
    cand = review["migration_candidates"][0]
    assert cand["kind"] == "indirect_migration_candidate" and cand["equivalence_inferred"] is False
    assert cand["observed_sites"] and cand["planned_declarations"]


def test_unresolved_reference_returns_undecided_with_known_targets_and_unresolved_sites_separate(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "unresolved"
    make_repo(
        root,
        "from app.provider.api import allowed_op\nfrom app.missing_mod import ghost\n"
        "def run() -> int:\n    return allowed_op()\n",
        "def allowed_op() -> int:\n    return 1\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"component": "consumer", "direction": "out"},
        current=current,
        digests=digests,
    )
    assert "app.provider.api" in review["known_targets"]
    assert "app.missing_mod" not in review["known_targets"]
    assert len(review["unresolved_sites"]) == 1
    u = review["unresolved_sites"][0]
    assert u["condition"] == "undecided" and u["target_module"] == "app.missing_mod"
    assert u["evidence_id"] and u["locations"]
    assert review["counts"]["unresolved_sites"] == 1
    assert review["condition_counts"]["undecided"] >= 1
    assert review["component_boundary"]["outbound_grants"] == 1


def test_stale_and_invalid_cursors_are_explicitly_refused(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch, dummy_assets: Path
) -> None:
    root = tmp_path / "cursors"
    make_repo(
        root,
        "from app.provider.api import allowed_op, extra_op\n"
        "def run() -> int:\n    return allowed_op() + extra_op()\n",
        "def allowed_op() -> int:\n    return 1\n\ndef extra_op() -> int:\n    return 2\n",
        provider_ops(("allowed_op", None), ("extra_op", None)),
        req(["api.allowed_op", "api.extra_op"]),
    )
    snap1, _ = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    p1 = query(
        snap1,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider", "limit": 1},
    )
    assert p1["truncated"] is True and isinstance(p1["next_cursor"], str)
    p2 = query(
        snap1,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider", "limit": 1, "cursor": p1["next_cursor"]},
    )
    assert p2["observed_accesses"] != p1["observed_accesses"]
    bad_cursor = f"{p1['next_cursor'].split(':')[0]}:999"
    for bad in (
        {"consumer": "consumer", "provider": "provider", "cursor": "bogus"},
        {"consumer": "consumer", "provider": "", "cursor": p1["next_cursor"]},
        {"consumer": "consumer", "provider": "provider", "cursor": bad_cursor},
    ):
        with pytest.raises(ValueError, match="stale or invalid"):
            query(snap1, root, "relationship_review", bad)
    (root / "src" / "app" / "provider" / "api.py").write_text(
        "def allowed_op() -> int:\n    return 10\n\ndef extra_op() -> int:\n    return 20\n",
        encoding="utf-8",
    )
    snap2, _ = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    with pytest.raises(ValueError, match="stale or invalid"):
        query(
            snap2,
            root,
            "relationship_review",
            {"consumer": "consumer", "provider": "provider", "cursor": p1["next_cursor"]},
        )
    with (
        _ExplorerServer(snap2, root, 0, assets_dir=dummy_assets) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            client.request(
                "GET",
                f"/api/v1/review?consumer=consumer&provider=provider&cursor={p1['next_cursor']}",
            )
            assert client.getresponse().status == 400
        finally:
            server.shutdown()
            running.result(timeout=3)


def test_target_mode_without_source_scan_discloses_missing_verification_evidence(
    tmp_path: Path, core_bin: Path
) -> None:
    root = tmp_path / "target_repo"
    (root / "provider").mkdir(parents=True)
    (root / "consumer").mkdir(parents=True)
    (root / ".archkeel.json").write_text(json.dumps(node("app")), encoding="utf-8")
    prov = node(
        "provider",
        provides=[
            {
                "id": "api",
                "operations": [
                    {"name": "fetch", "binding": "app.provider:fetch"},
                    {"name": "future", "binding": "app.provider:future", "lifecycle": "planned"},
                ],
            }
        ],
        types=[
            {
                "kind": "record",
                "name": "Item",
                "binding": "app.provider:Item",
                "fields": [{"name": "ok", "type": "bool"}],
            }
        ],
    )
    (root / "provider" / ".archkeel.json").write_text(json.dumps(prov), encoding="utf-8")
    (root / "consumer" / ".archkeel.json").write_text(
        json.dumps(req(["api.fetch"], uses=[{"type": "Item", "members": ["ok"]}])), encoding="utf-8"
    )
    contract = core_target.read_contract(root.resolve(), core_bin)
    snap = tmp_path / "target.sqlite3"
    ident = SnapshotIdentity(contract.revision.digest, "p", "target")
    core_target.publish_target(snap, root, ident, contract)
    review = query(
        snap, root, "relationship_review", {"consumer": "consumer", "provider": "provider"}
    )
    assert review["verification_mode"] == "target"
    assert review["verification_evidence_present"] is False
    assert "without a source scan" in review["missing_verification_evidence"]
    assert review["evaluated_contract_revision"] is None
    assert review["live_contract_revision"] == contract.revision.digest
    assert review["source_commit"] is None and review["source_digest"] is None
    assert review["input_freshness"] == "unknown" and review["stored_integrity"] == "not_verified"
    assert review["observed_accesses"] == [] and review["findings"] == []
    assert review["unresolved_sites"] == []
    assert review["counts"]["underlying_sites"] is None
    assert review["counts"]["unresolved_sites"] is None
    assert review["contract_grants"][0]["uses"] == [{"type": "Item", "members": ["ok"]}]
    assert [p["operation"] for p in review["planned_declarations"]] == ["future"]
    assert review["planned_declarations"][0]["observed_implementation"] is None


def test_real_core_member_uses_violation_is_uncovered_and_never_covered(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "uses_neg"
    prov = node(
        "provider",
        provides=[
            {"id": "api", "operations": [{"name": "Item", "binding": "app.provider.api:Item"}]}
        ],
        types=[
            {
                "kind": "opaque",
                "name": "Item",
                "binding": "app.provider.api:Item",
                "methods": [{"name": "ok"}, {"name": "secret"}],
            }
        ],
    )
    cons = req(["api.Item"], uses=[{"type": "Item", "members": ["ok"]}])
    make_repo(
        root,
        "from app.provider.api import Item\n"
        "def run(item: Item) -> tuple[str, str]:\n    return item.ok(), item.secret()\n",
        "class Item:\n"
        "    def ok(self) -> str:\n        return 'ok'\n"
        "    def secret(self) -> str:\n        return 'raw'\n",
        prov,
        cons,
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["contract_grants"][0]["uses"] == [{"type": "Item", "members": ["ok"]}]
    assert any(":uses:Item.secret" in str(f.get("observed_binding")) for f in review["findings"])
    secret = [s for s in review["observed_accesses"] if "secret" in str(s.get("binding"))]
    assert secret and all(
        s["condition"] == "uncovered" and s["finding_ids"] and s["causes"] for s in secret
    )
    ok = [s for s in review["observed_accesses"] if s.get("binding") == "app.provider.api:Item.ok"]
    assert ok and all(s["condition"] == "covered" for s in ok)
