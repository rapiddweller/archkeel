# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""#3013: a stored verdict must equal a fresh scan after a Git-ignored source changes.

The Git inventory is the only source: a collector reads no file outside it. Each case runs the
release core with a store, as Explorer does, and reads the stored verdicts as Explorer reads them.
"""

from __future__ import annotations

import json
import os
import sqlite3
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Any

RULE = "DOMAIN-NO-HTTP"
LIMIT = "SMALL-FILES"
CLEAN = "VALUE = 1\n"
BAD = "from shop.http import send\nVALUE = send()\nA = 1\nB = 2\nC = 3\nD = 4\n"
SEND = "def send():\n    return 1\n"
USER = ("src/shop/domain/user.py", "from shop.http.gen import send\nV = send()\n")
GIT = ["git", "-c", "user.name=T", "-c", "user.email=t@example.invalid"]
GIT += ["-c", "commit.gpgsign=false"]
BASE = {
    "archkeel.toml": '[scan]\nlanguage="python"\nroots=["src"]\nnamespace="shop"\n',
    "pyproject.toml": '[project]\nname="shop"\nversion="0"\nrequires-python=">=3.12"\n',
    "src/shop/__init__.py": "",
    "src/shop/domain/__init__.py": "",
    "src/shop/http/__init__.py": SEND,
    "README.md": "fixture\n",
}
NODES = (("src/shop/domain", "domain"), ("src/shop/http", "http"))
DART_CLEAN = "const value = 1;\n"
DART_SEND = "int send() => 1;\n"
DART_BAD = "import '../http/send.dart';\nfinal value = send();\n"
DART_BASE = {
    "archkeel.toml": '[scan]\nlanguage="dart"\nroots=["lib"]\nnamespace="shop"\n',
    "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.0.0\n",
    "lib/domain/order.dart": "const order = 1;\n",
    "lib/http/send.dart": DART_SEND,
    "README.md": "fixture\n",
}


def node(name: str) -> dict[str, Any]:
    return {"schema": "archkeel-contract-6", "id": name, "responsibilities": ["Own this."]}


def git(root: Path, *args: str) -> None:
    subprocess.run([*GIT, *args], cwd=root, check=True, capture_output=True)


def seed(root: Path, ignore: str, files: dict[str, str], *, dart: bool = False) -> None:
    """The fixture of the issue: the domain must not import HTTP, and files stay small."""
    rules = [
        {
            "id": RULE,
            "kind": "forbidden_dependency",
            "source": "shop.domain",
            "target": "shop.http",
            "include_type_checking": True,
            "rationale": "The domain must not depend on HTTP.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        },
        {
            "id": LIMIT,
            "kind": "limit",
            "metric": "physical_lines",
            "unit": "file",
            "max": 4,
            "source": {"include": ["src/**/*.py"]},
            "rationale": "Keep files small.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        },
    ]
    for name, text in {**(DART_BASE if dart else BASE), **files}.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    (root / ".archkeel.json").write_text(json.dumps({**node("shop"), "rules": rules}))
    for source, name in NODES:
        directory = source.replace("src/shop", "lib") if dart else source
        (root / directory / ".archkeel.json").write_text(json.dumps(node(name)))
    (root / ".gitignore").write_text(f"{ignore}\n")
    git(root, "init", "-q")
    git(root, "add", ".")
    git(root, "commit", "-qm", "seed")


def run(core: Path, args: list[str], request: dict[str, Any]) -> dict[str, Any]:
    done = subprocess.run(
        [str(core), *args],
        input=json.dumps(request).encode(),
        capture_output=True,
        env={**os.environ, "ARCHKEEL_ALLOW_BUILD": "0"},
        check=False,
    )
    assert done.returncode == 0, (args, done.stderr.decode())
    reply: dict[str, Any] = json.loads(done.stdout)
    return reply


@dataclass
class Scan:
    receipt: dict[str, Any]
    verdicts: list[tuple[str, str]]
    # Imports of a module of the scanned namespace that the store resolves as external.
    external_local: int
    gaps: list[str]


def scan(core: Path, root: Path, cache: Path) -> Scan:
    request = {
        "protocol": "archkeel-core-scan-2",
        "root": str(root),
        "config": "archkeel.toml",
        "mode": "verification",
        "explorer": True,
        "code_index": True,
        "topology": True,
    }
    receipt = run(core, ["scan", "--store", str(cache)], request)
    with sqlite3.connect(f"file:{receipt['store_path']}?mode=ro", uri=True) as db:
        verdicts = db.execute("SELECT id, status FROM rule_verdict ORDER BY id").fetchall()
        [external_local] = db.execute(
            "SELECT count(*) FROM relation WHERE kind = 'import_site' AND resolution = 'external' "
            "AND source_name LIKE 'shop%' AND (target LIKE '%shop.%' OR target LIKE '%:shop')"
        ).fetchone()
        gaps = [row[0] for row in db.execute("SELECT reason FROM collection_gap ORDER BY reason")]
    return Scan(receipt, verdicts, external_local, gaps)


def identity_matches(core: Path, root: Path, cache: Path, receipt: dict[str, Any]) -> bool:
    request = {
        "root": str(root),
        "config": "archkeel.toml",
        "cache_root": str(cache),
        "expected_evidence_key": receipt["evidence_key"],
        "expected_decision_key": receipt["decision_key"],
        "expected_code_key": receipt["code_store"]["code_key"],
    }
    return run(core, ["check-identity"], request)["matches_expected_decision"] is True


def verdict(found: Scan, rule: str) -> str:
    return dict(found.verdicts).get(rule, "missing")


def test_a_change_of_an_ignored_python_source_keeps_the_stored_verdict_equal_to_a_fresh_scan(
    release_core: Path, tmp_path: Path
) -> None:
    gen = "src/shop/domain/gen.py"
    for case, files in enumerate([{gen: CLEAN}, {}]):
        root, warm, cold = (tmp_path / f"{name}{case}" for name in ("repo", "warm", "cold"))
        root.mkdir()
        seed(root, gen, files)
        before = scan(release_core, root, warm)
        (root / gen).write_text(BAD)
        after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
        assert after.verdicts == fresh.verdicts
        assert verdict(before, RULE) == "PASS"
        assert verdict(fresh, RULE) == "PASS", "an ignored file is not scanned"
        assert verdict(fresh, LIMIT) == "PASS", "limit and dependency rules agree"


def test_a_tracked_file_in_an_ignored_directory_is_still_scanned(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    seed(root, "src/shop/domain/gen/", {})
    tracked = root / "src/shop/domain/gen/x.py"
    tracked.parent.mkdir(parents=True)
    tracked.write_text(BAD)
    git(root, "add", "-f", "src/shop/domain/gen/x.py")
    git(root, "commit", "-qm", "track")
    found = scan(release_core, root, tmp_path / "cache")
    assert verdict(found, RULE) == "FAIL"
    assert verdict(found, LIMIT) == "FAIL"


def test_a_tracked_import_of_an_ignored_or_missing_module_is_unknown_and_never_external(
    release_core: Path, tmp_path: Path
) -> None:
    for present in (True, False):
        root = tmp_path / f"repo-{present}"
        root.mkdir()
        files = dict([USER])
        if present:
            files["src/shop/http/gen.py"] = SEND
        seed(root, "src/shop/http/gen.py", files)
        found = scan(release_core, root, tmp_path / f"cache-{present}")
        assert verdict(found, RULE) == "UNKNOWN", f"ignored module present: {present}"
        assert found.external_local == 0, f"ignored module present: {present}"


def test_a_new_ignored_file_next_to_an_import_probe_changes_neither_key_nor_result(
    release_core: Path, tmp_path: Path
) -> None:
    root, warm, cold = tmp_path / "repo", tmp_path / "warm", tmp_path / "cold"
    root.mkdir()
    seed(root, "src/shop/http/gen.py", dict([USER]))
    before = scan(release_core, root, warm)
    (root / "src/shop/http/gen.py").write_text(SEND)
    assert identity_matches(release_core, root, warm, before.receipt)
    fresh = scan(release_core, root, cold)
    assert fresh.verdicts == before.verdicts
    assert fresh.receipt["evidence_key"] == before.receipt["evidence_key"]


def test_a_tracked_link_keeps_its_stored_result_when_its_missing_target_appears_ignored(
    release_core: Path, tmp_path: Path
) -> None:
    """Case B (#3013): a missing and an ignored link target are the same input.

    A tracked link points to a missing file inside the repository, and Git ignores that path. The
    target then appears with a forbidden import. The identity stays current, and a fresh scan gives
    the stored result.
    """
    root, warm, cold = tmp_path / "repo", tmp_path / "warm", tmp_path / "cold"
    root.mkdir()
    target = "src/shop/domain/missing.py"
    seed(root, target, {})
    (root / "src/shop/domain/gen.py").symlink_to("missing.py")
    git(root, "add", "src/shop/domain/gen.py")
    git(root, "commit", "-qm", "link")
    before = scan(release_core, root, warm)
    (root / target).write_text(BAD)
    assert identity_matches(release_core, root, warm, before.receipt)
    fresh = scan(release_core, root, cold)
    assert verdict(fresh, RULE) == verdict(before, RULE)
    assert fresh.receipt["evidence_key"] == before.receipt["evidence_key"]


def test_a_tracked_link_to_an_ignored_large_file_does_not_change_the_file_limit(
    release_core: Path, tmp_path: Path
) -> None:
    """Case B (#3013): the limit rule does not measure a target outside the Git inventory.

    A tracked link points to a missing file inside the repository, and Git ignores that path. The
    target then appears with more lines than the limit. The identity stays current, and a fresh
    scan gives the stored limit verdict.
    """
    root, warm, cold = tmp_path / "repo", tmp_path / "warm", tmp_path / "cold"
    root.mkdir()
    target = "src/shop/domain/big.py"
    seed(root, target, {})
    (root / "src/shop/domain/gen.py").symlink_to("big.py")
    git(root, "add", "src/shop/domain/gen.py")
    git(root, "commit", "-qm", "link")
    before = scan(release_core, root, warm)
    (root / target).write_text(BAD)
    assert identity_matches(release_core, root, warm, before.receipt)
    fresh = scan(release_core, root, cold)
    assert verdict(fresh, LIMIT) == verdict(before, LIMIT)
    assert verdict(before, LIMIT) == "UNKNOWN", "the link is unreadable, not small"
    assert fresh.receipt["evidence_key"] == before.receipt["evidence_key"]


def test_a_change_of_an_ignored_dart_source_keeps_the_stored_verdict_equal_to_a_fresh_scan(
    release_core: Path, tmp_path: Path
) -> None:
    gen = "lib/domain/gen.dart"
    for case, files in enumerate([{gen: DART_CLEAN}, {}]):
        root, warm, cold = (tmp_path / f"{name}{case}" for name in ("repo", "warm", "cold"))
        root.mkdir()
        seed(root, gen, files, dart=True)
        before = scan(release_core, root, warm)
        (root / gen).write_text(DART_BAD)
        after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
        assert after.verdicts == fresh.verdicts
        assert verdict(before, RULE) == "PASS"
        assert verdict(fresh, RULE) == "PASS", "an ignored file is not scanned"


def test_an_import_of_an_ignored_generated_dart_file_names_it_and_a_way_that_works(
    release_core: Path, tmp_path: Path
) -> None:
    gen = "lib/http/gen.g.dart"
    user = {"lib/domain/user.dart": "import '../http/gen.g.dart';\nfinal v = send();\n"}
    found = []
    for present in (True, False):
        root = tmp_path / f"repo-{present}"
        root.mkdir()
        seed(root, "*.g.dart", {**user, **({gen: DART_SEND} if present else {})}, dart=True)
        found.append(scan(release_core, root, tmp_path / f"cache-{present}"))
        assert verdict(found[-1], RULE) == "UNKNOWN", f"ignored file present: {present}"
    assert found[0].gaps == found[1].gaps
    [gap] = found[0].gaps
    assert f"matches the generated file {gen} (missing, or ignored by Git)" in gap
    assert f"`git add -f {gen}`" in gap
    root = tmp_path / "repo-True"
    git(root, "add", "-f", gen)
    tracked = scan(release_core, root, tmp_path / "cache-True")
    assert (verdict(tracked, RULE), tracked.gaps) == ("FAIL", [])


def test_a_tracked_dart_link_gives_one_result_when_its_ignored_target_appears(
    release_core: Path, tmp_path: Path
) -> None:
    for case, (link, target) in enumerate(
        [("lib/domain/gen.dart", "../../gen/gen.dart"), ("lib/domain/gen", "../../gen")]
    ):
        root, warm, cold = (tmp_path / f"{name}{case}" for name in ("repo", "warm", "cold"))
        root.mkdir()
        seed(root, "/gen/", {}, dart=True)
        (root / link).symlink_to(target)
        git(root, "add", link)
        git(root, "commit", "-qm", "link")
        before = scan(release_core, root, warm)
        (root / "gen").mkdir()
        (root / "gen/gen.dart").write_text(DART_BAD)
        after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
        assert (after.verdicts, after.gaps) == (fresh.verdicts, fresh.gaps)
        assert verdict(before, RULE) == "UNKNOWN", link
        assert any("symlink" in gap for gap in before.gaps), before.gaps
