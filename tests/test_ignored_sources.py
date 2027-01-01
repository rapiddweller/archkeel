# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""#3013: a stored verdict must equal a fresh scan after a Git-ignored source changes.

The key binds the Git inventory and each declared extra input. Each case runs the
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

import pytest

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


@pytest.mark.skipif(os.name == "nt", reason="chmod does not revoke read access on Windows")
@pytest.mark.parametrize(
    ("ignore_name", "tracked"),
    [
        ("src/shop/domain/.gitignore", False),
        (".git/info/exclude", False),
        (".gitignore", False),
        ("src/shop/domain/.gitignore", True),
    ],
)
def test_unreadable_ignore_file_cannot_hide_a_violation(
    release_core: Path, tmp_path: Path, ignore_name: str, tracked: bool
) -> None:
    root, warm, cold = (tmp_path / name for name in ("repo", "warm", "cold"))
    root.mkdir()
    gen = "src/shop/domain/gen.py"
    excludes = tmp_path / "global-excludes"
    excludes.write_text(f"/{gen}\n")
    seed(root, "", {})
    git(root, "config", "core.excludesFile", str(excludes))
    ignore = root / ignore_name
    ignore.write_text(f"!/{gen}\n" if ignore.parent != root / "src/shop/domain" else "!gen.py\n")
    (root / gen).write_text(BAD)
    if tracked:
        git(root, "add", "-f", gen)
    before = scan(release_core, root, warm)
    assert (verdict(before, RULE), verdict(before, LIMIT), before.gaps) == ("FAIL", "FAIL", [])

    ignore.chmod(0)
    try:
        if os.access(ignore, os.R_OK):
            pytest.skip("this user can read a file with mode 000")
        after = scan(release_core, root, warm)
        fresh = scan(release_core, root, cold)
        assert (after.verdicts, after.gaps) == (fresh.verdicts, fresh.gaps)
        expected = "FAIL" if tracked else "UNKNOWN"
        assert verdict(fresh, RULE) == expected
        assert verdict(fresh, LIMIT) == expected
        assert any(ignore_name in gap for gap in fresh.gaps), fresh.gaps
        assert not identity_matches(release_core, root, warm, before.receipt)
        assert identity_matches(release_core, root, warm, after.receipt)
    finally:
        ignore.chmod(0o644)

    assert not identity_matches(release_core, root, warm, after.receipt)
    assert scan(release_core, root, warm).verdicts == before.verdicts


@pytest.mark.skipif(os.name == "nt", reason="chmod does not revoke read access on Windows")
def test_store_identity_binds_the_git_warning_state_without_its_text(
    release_core: Path, tmp_path: Path
) -> None:
    root, cache, fresh_cache = (tmp_path / name for name in ("repo", "cache", "fresh"))
    root.mkdir()
    seed(root, "", {})
    global_excludes = tmp_path / "global-excludes"
    global_excludes.write_text("never-present.py\n")
    git(root, "config", "core.excludesFile", str(global_excludes))
    ignore = root / ".git/info/exclude"
    before = scan(release_core, root, cache)
    assert verdict(before, RULE) == "PASS"
    ignore.chmod(0)
    try:
        if os.access(ignore, os.R_OK):
            pytest.skip("this user can read a file with mode 000")
        assert not identity_matches(release_core, root, cache, before.receipt)
        local_warning = scan(release_core, root, cache)
        assert verdict(local_warning, RULE) == "UNKNOWN"
        assert any(".git/info/exclude" in gap for gap in local_warning.gaps), local_warning.gaps
    finally:
        ignore.chmod(0o644)

    global_excludes.chmod(0)
    try:
        assert identity_matches(release_core, root, cache, local_warning.receipt)
        global_warning = scan(release_core, root, fresh_cache)
        assert verdict(global_warning, RULE) == "UNKNOWN"
        assert any("global-excludes" in gap for gap in global_warning.gaps), global_warning.gaps
    finally:
        global_excludes.chmod(0o644)

    assert local_warning.receipt["evidence_key"] == global_warning.receipt["evidence_key"]
    assert before.receipt["evidence_key"] != global_warning.receipt["evidence_key"]


def test_git_tracing_does_not_change_the_stored_verdict(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, cache, home = (tmp_path / name for name in ("repo", "cache", "home"))
    root.mkdir()
    home.mkdir()
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("USERPROFILE", str(home))
    monkeypatch.setenv("XDG_CONFIG_HOME", str(home))
    seed(root, "", {})
    before = scan(release_core, root, cache)
    assert (verdict(before, RULE), before.gaps) == ("PASS", [])

    (home / ".gitconfig").write_text(
        "[trace2]\nnormalTarget = 1\nperfTarget = 1\neventTarget = 1\n"
    )
    for setting in (
        "GIT_TRACE",
        "GIT_TRACE2",
        "GIT_TRACE2_PERF",
        "GIT_TRACE2_EVENT",
        "GIT_TRACE_PERFORMANCE",
        "GIT_TRACE_SETUP",
        "GIT_CURL_VERBOSE",
    ):
        monkeypatch.setenv(setting, "1")
    assert identity_matches(release_core, root, cache, before.receipt)
    after = scan(release_core, root, cache)
    assert (verdict(after, RULE), verdict(after, LIMIT), after.gaps) == ("PASS", "PASS", [])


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


def status_and_gaps(core: Path, root: Path, cache: Path) -> tuple[str, list[str]]:
    found = scan(core, root, cache)
    return verdict(found, RULE), found.gaps


def test_a_source_in_a_submodule_is_a_gap_that_names_the_file(
    release_core: Path, tmp_path: Path
) -> None:
    for dart, name, text in ((False, "m.py", CLEAN), (True, "m.dart", DART_CLEAN)):
        root, module = tmp_path / f"repo-{dart}", tmp_path / f"module-{dart}"
        root.mkdir()
        module.mkdir()
        (module / name).write_text(text)
        git(module, "init", "-q")
        git(module, "add", ".")
        git(module, "commit", "-qm", "module")
        seed(root, "/gen/", {}, dart=dart)
        at = f"{'lib' if dart else 'src/shop'}/domain/mod"
        git(root, "-c", "protocol.file.allow=always", "submodule", "add", "-q", str(module), at)
        git(root, "commit", "-qm", "submodule")
        status, gaps = status_and_gaps(release_core, root, tmp_path / f"cache-{dart}")
        assert status == "UNKNOWN", name
        assert [gap for gap in gaps if f"{at}/{name}" in gap], gaps


def test_each_ignored_package_file_is_an_input(release_core: Path, tmp_path: Path) -> None:
    """The survey looks up each file by name: one that appears, also ignored, must hold the rule."""
    sdk = "environment:\n  sdk: ^3.5.0\n"
    files = {
        "pubspec.yaml": f"name: shop\n{sdk}workspace:\n  - other\n",
        "other/pubspec.yaml": f"name: other\n{sdk}resolution: workspace\n",
        "lib/domain/user.dart": "import 'package:shop/domain/order.dart';\nconst v = order;\n",
    }
    inputs = {
        ".dart_tool/package_config.json": '{"configVersion": 2, "packages": []}',
        "pubspec_overrides.yaml": "dependency_overrides:\n  api:\n    path: lib/http\n",
        "pubspec.lock": "packages: {}\n",
        "package_config.json": '{"configVersion": 2, "packages": []}',
        ".packages": "shop:lib/http\n",
        "other/pubspec_overrides.yaml": "dependency_overrides:\n  api:\n    path: ../lib/http\n",
        # Dart takes the first configuration above a source file (Dart package configuration v2).
        "lib/domain/.dart_tool/package_config.json": '{"configVersion": 2, "packages": []}',
        "lib/domain/pubspec.yaml": "name: inner\n",
        "lib/domain/pubspec_overrides.yaml": "dependency_overrides: {}\n",
        "lib/domain/package_config.json": '{"configVersion": 2, "packages": []}',
        "lib/domain/.packages": "shop:../http\n",
    }
    for case, (name, text) in enumerate(inputs.items()):
        root, warm, cold = (tmp_path / f"{at}{case}" for at in ("repo", "warm", "cold"))
        root.mkdir()
        seed(root, name, files, dart=True)
        before = scan(release_core, root, warm)
        assert (verdict(before, RULE), before.gaps) == ("PASS", []), name
        (root / name).parent.mkdir(exist_ok=True)
        (root / name).write_text(text)
        assert not identity_matches(release_core, root, warm, before.receipt), name
        after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
        assert (after.verdicts, after.gaps) == (fresh.verdicts, fresh.gaps), name
        assert verdict(fresh, RULE) == "UNKNOWN", name
        nested = name.startswith("lib/")
        named = name.removesuffix("/package_config.json") if ".dart_tool" in name else name
        assert not nested or any(named in gap for gap in fresh.gaps), fresh.gaps


def test_a_tracked_link_out_of_the_inventory_is_a_gap_only_when_sources_can_be_behind_it(
    release_core: Path, tmp_path: Path
) -> None:
    """The name of the link decides. An ignored target and a missing target give one result."""
    for dart, ext in ((True, "dart"), (False, "py")):
        directory, up = ("lib/domain", "../..") if dart else ("src/shop/domain", "../../..")
        bad = DART_BAD if dart else BAD
        cases = [
            (f"gen.{ext}", f"gen/gen.{ext}", "UNKNOWN"),
            ("gen", "gen", "UNKNOWN"),
            # A known limit: this name can also be a directory, and the scan does not look.
            ("LICENSE", "gen/LICENSE", "UNKNOWN"),
            ("daten.json", "gen/daten.json", "PASS"),
            ("notes.md", "gen/notes.md", "PASS"),
            # A known limit: a directory with the name of a data file.
            ("x.d", "gen/x.d", "PASS"),
        ]
        # Python imports these files too, and the scan cannot read them (#3146).
        modules = [] if dart else [f"nat.{suffix}" for suffix in ("pyi", "pyw", "so", "pyd", "pyc")]
        cases += [(name, f"gen/{name}", "UNKNOWN") for name in modules]
        files = {f"gen/gen.{ext}": bad, f"gen/x.d/send.{ext}": bad}
        files |= {f"gen/{name}": "{}\n" for name in ("LICENSE", "daten.json", "notes.md", *modules)}
        for case, (name, target, expected) in enumerate(cases):
            for present in (True, False):
                at = f"{ext}{case}{present}"
                root, link = tmp_path / f"repo-{at}", f"{directory}/{name}"
                root.mkdir()
                seed(root, "/gen/", files if present else {}, dart=dart)
                (root / link).symlink_to(f"{up}/{target}")
                git(root, "add", "-f", link)
                git(root, "commit", "-qm", "link")
                status, gaps = status_and_gaps(release_core, root, tmp_path / f"cache-{at}")
                assert status == expected, (link, present, gaps)
                assert any(link in gap for gap in gaps) == (expected == "UNKNOWN"), gaps


def test_a_dart_link_out_of_the_repository_follows_the_same_rule(
    release_core: Path, tmp_path: Path
) -> None:
    cases = [("host.dart", "UNKNOWN"), ("etc", "UNKNOWN"), ("up.md", "PASS")]
    for case, (name, expected) in enumerate(cases):
        root = tmp_path / f"repo{case}"
        root.mkdir()
        seed(root, "/gen/", {}, dart=True)
        (root / "lib/domain" / name).symlink_to("/etc")
        git(root, "add", "-f", f"lib/domain/{name}")
        git(root, "commit", "-qm", "link")
        status, gaps = status_and_gaps(release_core, root, tmp_path / f"cache{case}")
        assert status == expected, (name, gaps)


def test_an_import_through_a_document_link_to_an_ignored_directory_is_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    user = {"lib/domain/user.dart": "import 'x.d/send.dart';\nfinal value = send();\n"}
    seed(root, "/gen.d/", {**user, "gen.d/send.dart": DART_BAD}, dart=True)
    (root / "lib/domain/x.d").symlink_to("../../gen.d")
    git(root, "add", "-f", "lib/domain/x.d")
    git(root, "commit", "-qm", "link")
    status, gaps = status_and_gaps(release_core, root, tmp_path / "cache")
    assert status == "UNKNOWN", gaps


TS_BASE = {
    "archkeel.toml": '[scan]\nlanguage="typescript"\nroots=["src"]\nnamespace="shop"\n',
    "tsconfig.json": json.dumps(
        {
            "compilerOptions": {
                "target": "ES2022",
                "module": "ESNext",
                "moduleResolution": "bundler",
            },
            "include": ["src/**/*.ts"],
        }
    ),
    "package.json": json.dumps({"name": "shop", "type": "module"}),
    "src/domain/order.ts": "export const order = 1;\n",
    "src/http/send.ts": "export function send() { return 1; }\n",
    "README.md": "fixture\n",
}
TS_CLEAN = "export const value = 1;\n"
TS_BAD = "import { send } from '../http/send';\nexport const value = send();\n"


def seed_ts(root: Path, ignore: str, files: dict[str, str]) -> None:
    rules = [
        {
            "id": RULE,
            "kind": "forbidden_dependency",
            "source": "shop.src.domain",
            "target": "shop.src.http",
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
            "source": {"include": ["src/**/*.ts"]},
            "rationale": "Keep files small.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        },
    ]
    for name, text in {**TS_BASE, **files}.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    (root / ".archkeel.json").write_text(json.dumps({**node("shop"), "rules": rules}))
    for source, name in (("src/domain", "domain"), ("src/http", "http")):
        (root / source / ".archkeel.json").write_text(json.dumps(node(name)))
    (root / ".gitignore").write_text(f"{ignore}\n")
    git(root, "init", "-q")
    git(root, "add", ".")
    git(root, "commit", "-qm", "seed")


@pytest.mark.parametrize(
    ("ignored", "initial", "updated"),
    [
        ("src/domain/gen.ts", TS_CLEAN, TS_BAD),
        ("src/domain/gen.ts", None, TS_BAD),
        (
            "src/domain/gen.d.ts",
            "export declare const x: number;\n",
            "export type T = import('../http/send').NonExistent;\n",
        ),
    ],
)
def test_a_change_or_appearance_of_an_ignored_typescript_input_keeps_stored_equal_to_fresh(
    release_core: Path, tmp_path: Path, ignored: str, initial: str | None, updated: str
) -> None:
    root, warm, cold = (tmp_path / name for name in ("repo", "warm", "cold"))
    root.mkdir()
    seed_ts(root, ignored, {ignored: initial} if initial is not None else {})
    before = scan(release_core, root, warm)
    target = root / ignored
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(updated)
    after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
    assert after.verdicts == fresh.verdicts
    assert after.gaps == fresh.gaps
    assert verdict(before, RULE) == "PASS"
    assert verdict(fresh, RULE) == "PASS", "an ignored project file is not scanned"


def test_ignored_typescript_package_mapping_cannot_change_stored_vs_fresh(
    release_core: Path, tmp_path: Path
) -> None:
    root, warm, cold = (tmp_path / name for name in ("repo", "warm", "cold"))
    root.mkdir()
    manifest = "src/domain/package.json"
    user = {
        "src/domain/user.ts": "import { send } from '#send';\nexport const v = send();\n",
        "src/domain/sub/send.ts": "export function send() { return 1; }\n",
    }
    seed_ts(root, manifest, user)
    before = scan(release_core, root, warm)
    assert verdict(before, RULE) == "UNKNOWN"
    (root / manifest).write_text('{"name": "sub", "imports": {"#send": "./sub/send.ts"}}\n')
    after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
    assert (after.verdicts, after.gaps) == (fresh.verdicts, fresh.gaps)
    assert verdict(fresh, RULE) == "UNKNOWN"
    # A tracked root package.json mapping into http triggers FAIL (valid subpath import syntax).
    tracked_root = tmp_path / "tracked"
    tracked_root.mkdir()
    seed_ts(
        tracked_root,
        "",
        {
            "src/domain/user.ts": "import { send } from '#send';\nexport const v = send();\n",
            "package.json": json.dumps(
                {"name": "shop", "type": "module", "imports": {"#send": "./src/http/send.ts"}}
            ),
        },
    )
    tracked = scan(release_core, tracked_root, tmp_path / "tracked-cache")
    assert verdict(tracked, RULE) == "FAIL"


@pytest.mark.parametrize("change", ["remove", "edit"])
def test_typescript_package_change_invalidates_stored_pass(
    release_core: Path, tmp_path: Path, change: str
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    files = {
        "src/domain/user.ts": "import { helper } from 'pkg';\nexport const v = helper();\n",
        "node_modules/pkg/package.json": json.dumps(
            {"name": "pkg", "main": "index.js", "types": "index.d.ts"}
        ),
        "node_modules/pkg/index.js": "export function helper() { return 1; }\n",
        "node_modules/pkg/index.d.ts": "export declare function helper(): number;\n",
    }
    seed_ts(root, "node_modules/", files)
    found = scan(release_core, root, tmp_path / "cache")
    assert verdict(found, RULE) == "PASS"

    assert identity_matches(release_core, root, tmp_path / "cache", found.receipt)
    package = root / "node_modules/pkg"
    if change == "remove":
        package.rename(tmp_path / "removed-package")
    else:
        (package / "index.d.ts").write_text("export declare function helper(): string;\n")
    fresh = scan(release_core, root, tmp_path / "cold")
    assert verdict(fresh, RULE) == ("UNKNOWN" if change == "remove" else "PASS")
    matched = identity_matches(release_core, root, tmp_path / "cache", found.receipt)
    after = scan(release_core, root, tmp_path / "cache")
    assert (matched, after.verdicts, after.gaps) == (False, fresh.verdicts, fresh.gaps)


def test_a_tracked_typescript_violation_is_still_fail(release_core: Path, tmp_path: Path) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    seed_ts(root, "", {"src/domain/gen.ts": TS_BAD})
    found = scan(release_core, root, tmp_path / "cache")
    assert verdict(found, RULE) == "FAIL"


def seed_jvm(root: Path, lang: str, ext: str, ignore: str, files: dict[str, str]) -> None:
    order = (
        "package shop.domain;\nclass Order {}\n"
        if lang == "java"
        else "package shop.domain\nclass Order\n"
    )
    pom = (
        "<project><groupId>shop</groupId><artifactId>app</artifactId>"
        "<version>1</version></project>\n"
    )
    base = {
        "archkeel.toml": (
            f'[scan]\nlanguage="{lang}"\nroots=["src/main/{lang}"]\nnamespace="shop"\n'
        ),
        "pom.xml": pom,
        f"src/main/{lang}/domain/Order.{ext}": order,
        "README.md": "fixture\n",
    }
    rules = [
        {
            "id": LIMIT,
            "kind": "limit",
            "metric": "physical_lines",
            "unit": "file",
            "max": 4,
            "source": {"include": [f"src/main/{lang}/**/*.{ext}"]},
            "rationale": "Keep files small.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        }
    ]
    for name, text in {**base, **files}.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    (root / ".archkeel.json").write_text(json.dumps({**node("shop"), "rules": rules}))
    (root / ".gitignore").write_text(f"{ignore}\n")
    git(root, "init", "-q")
    git(root, "add", ".")
    git(root, "commit", "-qm", "seed")


@pytest.mark.parametrize(("lang", "ext"), [("java", "java"), ("kotlin", "kt")])
def test_a_change_or_appearance_of_an_ignored_jvm_source_keeps_stored_equal_to_fresh(
    release_core: Path, tmp_path: Path, lang: str, ext: str
) -> None:
    gen = f"src/main/{lang}/domain/Gen.{ext}"
    clean = (
        "package shop.domain\nclass Gen\n"
        if lang == "kotlin"
        else "package shop.domain;\nclass Gen {}\n"
    )
    big = "\n".join([f"// line {i}" for i in range(6)] + [clean])
    for case, files in enumerate([{gen: clean}, {}]):
        root, warm, cold = (tmp_path / f"{name}{case}" for name in ("repo", "warm", "cold"))
        root.mkdir()
        seed_jvm(root, lang, ext, gen, files)
        before = scan(release_core, root, warm)
        (root / gen).write_text(big)
        after, fresh = scan(release_core, root, warm), scan(release_core, root, cold)
        assert after.verdicts == fresh.verdicts
        assert verdict(before, LIMIT) == "PASS"
        assert verdict(fresh, LIMIT) == "PASS"
    tracked = tmp_path / "tracked"
    tracked.mkdir()
    seed_jvm(tracked, lang, ext, "", {gen: big})
    assert verdict(scan(release_core, tracked, tmp_path / "tracked-cache"), LIMIT) == "FAIL"


def test_java_tracked_symlink_uses_full_git_inventory_not_only_java_candidates(
    release_core: Path, tmp_path: Path
) -> None:
    # A tracked .java symlink pointing to a tracked non-.java file must stay readable.
    root = tmp_path / "tracked-target"
    root.mkdir()
    target = "src/main/java/domain/Order.source"
    link = "src/main/java/domain/Link.java"
    seed_jvm(root, "java", "java", "", {target: "package shop.domain;\nclass Link {}\n"})
    (root / link).symlink_to("Order.source")
    git(root, "add", link)
    git(root, "commit", "-qm", "link")
    found = scan(release_core, root, tmp_path / "tracked-cache")
    assert verdict(found, LIMIT) == "PASS"

    # A tracked .java symlink pointing to an ignored target must not change when target appears.
    ign_root, warm, cold = (tmp_path / name for name in ("ign-repo", "warm", "cold"))
    ign_root.mkdir()
    ign_target = "src/main/java/domain/Hidden.java"
    seed_jvm(ign_root, "java", "java", ign_target, {})
    (ign_root / link).symlink_to("Hidden.java")
    git(ign_root, "add", link)
    git(ign_root, "commit", "-qm", "link")
    before = scan(release_core, ign_root, warm)
    (ign_root / ign_target).write_text("\n".join(f"// {i}" for i in range(8)) + "\n")
    after, fresh = scan(release_core, ign_root, warm), scan(release_core, ign_root, cold)
    assert (after.verdicts, after.gaps) == (fresh.verdicts, fresh.gaps)
    assert verdict(before, LIMIT) == verdict(fresh, LIMIT)


def test_ignored_build_lib_stale_contract_does_not_refuse_scan(
    release_core: Path, tmp_path: Path
) -> None:
    """#2442: ignored build/lib/.archkeel.json copies must not enter contract discovery."""
    root = tmp_path / "repo"
    root.mkdir()
    stale = "build/lib/shop/authoring/.archkeel.json"
    seed(
        root,
        "build/",
        {
            "build/lib/shop/__init__.py": "",
            "build/lib/shop/authoring/README": "sibling\n",
            "build/lib/shop/domain/__init__.py": BAD,
            stale: json.dumps(
                {
                    "schema": "archkeel-contract-6",
                    "id": "stale-authoring",
                    "responsibilities": ["Stale wheel build copy."],
                    "requires": [
                        {
                            "component": "removed-provider",
                            "rationale": "Only present in stale build copy.",
                            "through": [],
                        }
                    ],
                }
            ),
        },
    )
    git(root, "add", "-f", "build/lib/shop/authoring/README")
    git(root, "commit", "-qm", "force-track non-contract sibling")
    found = scan(release_core, root, tmp_path / "cache")
    assert verdict(found, RULE) == "PASS"
    assert verdict(found, LIMIT) == "PASS"
    assert found.gaps == []

    # A force-tracked contract node inside an ignored directory is still discovered.
    tracked_node = "build/lib/tracked/.archkeel.json"
    target = root / tracked_node
    target.parent.mkdir(parents=True)
    target.write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "tracked-inside-ignored",
                "responsibilities": ["Tracked node."],
                "requires": [
                    {
                        "component": "missing-provider",
                        "rationale": "Must still be discovered when tracked.",
                        "through": [],
                    }
                ],
            }
        )
    )
    git(root, "add", "-f", tracked_node)
    git(root, "commit", "-qm", "track node")
    req = {
        "protocol": "archkeel-core-scan-2",
        "root": str(root.resolve()),
        "config": "archkeel.toml",
        "mode": "verification",
    }
    refused = subprocess.run(
        [str(release_core), "scan", "--store", str((tmp_path / "cache2").resolve())],
        input=json.dumps(req).encode(),
        capture_output=True,
        env={**os.environ, "ARCHKEEL_ALLOW_BUILD": "0"},
        check=False,
    )
    assert refused.returncode == 2
    err = refused.stderr.decode()
    assert "tracked-inside-ignored" in err
    assert "stale-authoring" not in err


def test_contract_edit_refuses_to_overwrite_hidden_ignored_component(
    release_core: Path, tmp_path: Path
) -> None:
    """#2442: add_component must not overwrite an existing node inside an ignored directory."""
    root = tmp_path / "repo"
    root.mkdir()
    hidden = "ignored_comp/.archkeel.json"
    original = json.dumps(node("existing-ignored"))
    seed(root, "ignored_comp/", {hidden: original})
    read_req = {
        "protocol": "archkeel-core-scan-2",
        "root": str(root.resolve()),
        "mode": "contract_v2",
    }
    first = run(release_core, ["scan"], read_req)
    rev = first["document_revision"]
    edit_req = {
        **read_req,
        "mode": "contract_edit",
        "expected_revision": rev,
        "edit": {
            "op": "add_component",
            "directory": "ignored_comp",
            "id": "replacement",
            "responsibilities": ["Must not overwrite existing ignored node."],
        },
    }
    refused = run(release_core, ["scan"], edit_req)
    assert refused["outcome"] == "refused", refused
    assert refused["cause"] == "exists", refused
    assert (root / hidden).read_text() == original

    # Adding a normal unignored component succeeds and matches the next read revision.
    add_req = {
        **read_req,
        "mode": "contract_edit",
        "expected_revision": rev,
        "edit": {
            "op": "add_component",
            "directory": "orders",
            "id": "orders",
            "responsibilities": ["Own orders."],
        },
    }
    applied = run(release_core, ["scan"], add_req)
    assert applied["outcome"] == "applied", applied
    after = run(release_core, ["scan"], read_req)
    assert after["document_revision"] == applied["revision"]
    assert any(c["id"] == "orders" for c in after["components"])
