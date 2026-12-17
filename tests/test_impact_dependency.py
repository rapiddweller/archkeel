# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

import asyncio
import subprocess
from contextlib import ExitStack
from pathlib import Path

import pytest
from mcp_support import client_for

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.source.impact_dependency import SourcePath, dependency_impact
from archkeel.explorer.source.impact_git import ImpactGitError


def _git(repo: Path, *args: str) -> str:
    return subprocess.check_output(
        ["git", "-C", str(repo), *args], stderr=subprocess.PIPE, text=True
    ).strip()


def _write(repo: Path, name: str, text: str) -> None:
    file = repo / name
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text)


def _commit(repo: Path) -> str:
    _git(repo, "add", "--all")
    _git(
        repo,
        "-c",
        "user.name=Impact",
        "-c",
        "user.email=impact@localhost",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "-qm",
        "fixture",
    )
    return _git(repo, "rev-parse", "HEAD")


@pytest.fixture
def pair(tmp_path: Path) -> tuple[Path, Path, str]:
    consumer, dependency = tmp_path / "consumer", tmp_path / "dependency"
    for repo in (consumer, dependency):
        repo.mkdir()
        _git(repo, "init", "--template=", "-q")
    _write(
        dependency,
        "pyproject.toml",
        '[project]\nname = "test_pkg"\nversion = "1.0rc7"\n'
        '[tool.maturin]\npython-packages = ["test_pkg"]\n',
    )
    _write(dependency, "test_pkg/__init__.py", "")
    _write(dependency, "test_pkg/old.py", "def removed():\n    return 1\n")
    pinned = _commit(dependency)
    _write(
        consumer, "src/app.py", "from test_pkg.old import removed\n\ndef run():\n    removed()\n"
    )
    _write(consumer, "tests/test_app.py", "from app import run\n\ndef test_run():\n    run()\n")
    _write(
        consumer,
        "pyproject.toml",
        f'''
[project]
name = "consumer"
[project.optional-dependencies]
worker = ["test-pkg==1.0rc7"]
[tool.test-pkg-contract]
producer-commit = "{pinned}"
[tool.pytest.ini_options]
pythonpath = ["src"]
''',
    )
    _write(
        consumer,
        "uv.lock",
        """
[[package]]
name = "test-pkg"
version = "1.0rc7"
source = { registry = "https://example.invalid/simple" }
""",
    )
    _commit(consumer)
    return consumer, dependency, pinned


def test_dependency_stages_only_python_package_and_preserves_consumer(
    pair: tuple[Path, Path, str],
) -> None:
    consumer, dependency, pinned = pair
    (dependency / "test_pkg/old.py").unlink()
    _write(dependency, "test_pkg/new.py", "def added():\n    return 2\n")
    _write(dependency, "tests/test_dependency.py", "def test_extra():\n    pass\n")
    _write(consumer, "tests/test_new.py", "def test_new():\n    pass\n")
    _write(consumer, "test/test_other.py", "def test_other():\n    pass\n")
    before_status = [_git(repo, "status", "--porcelain") for repo in (consumer, dependency)]
    with dependency_impact(consumer, dependency) as result:
        assert result.before_id == pinned
        assert result.after_id == "working-tree"
        assert result.distribution == "test-pkg"
        assert result.version == "1.0rc7"
        assert [change.status for change in result.changes] == ["added", "deleted"]
        assert result.changes[0].after_path == "test_pkg/new.py"
        assert result.changes[1].before_ranges == ((1, 2),)
        common = ("app.py", "tests/test_app.py", "tests/test_new.py", "test/test_other.py")
        for path in common:
            assert (result.before_root / path).read_bytes() == (
                result.after_root / path
            ).read_bytes()
        assert result.before_provenance["app.py"] == SourcePath(consumer, "src/app.py")
        assert result.before_provenance["test_pkg/old.py"] == SourcePath(
            dependency, "test_pkg/old.py"
        )
        assert result.after_provenance["test_pkg/new.py"] == SourcePath(
            dependency, "test_pkg/new.py"
        )
        assert "tests/test_dependency.py" not in result.after_provenance
        assert (result.after_root / result.config).is_file()
    assert not result.before_root.exists()
    assert [_git(repo, "status", "--porcelain") for repo in (consumer, dependency)] == before_status


def test_dependency_preserves_provenance_across_package_layout_change(
    pair: tuple[Path, Path, str],
) -> None:
    consumer, dependency, _ = pair
    (dependency / "src").mkdir()
    (dependency / "test_pkg").rename(dependency / "src/test_pkg")
    pyproject = dependency / "pyproject.toml"
    pyproject.write_text(pyproject.read_text() + 'python-source = "src"\n')
    with dependency_impact(consumer, dependency) as result:
        assert result.changes == ()
        assert result.before_provenance["test_pkg/old.py"].path == "test_pkg/old.py"
        assert result.after_provenance["test_pkg/old.py"].path == "src/test_pkg/old.py"


@pytest.mark.parametrize(
    ("file", "old", "new", "expected"),
    [
        ("pyproject.toml", "==1.0rc7", ">=1.0rc7", "unconditional exact pin"),
        ("pyproject.toml", "producer-commit", "wrong-key", "pinned producer commit"),
        ("uv.lock", "1.0rc7", "1.0rc8", "does not confirm one release"),
        ("uv.lock", "registry", "directory", "does not confirm a registry source"),
    ],
)
def test_dependency_refuses_incomplete_pin(
    pair: tuple[Path, Path, str], file: str, old: str, new: str, expected: str
) -> None:
    consumer, dependency, _ = pair
    source = consumer / file
    source.write_text(source.read_text().replace(old, new))
    with pytest.raises(ImpactGitError, match=expected):
        with dependency_impact(consumer, dependency):
            pytest.fail("accepted incomplete dependency evidence")


def test_dependency_refuses_consumer_package_shadowing(pair: tuple[Path, Path, str]) -> None:
    consumer, dependency, _ = pair
    _write(consumer, "src/test_pkg.py", "shadow = True\n")
    with pytest.raises(ImpactGitError, match="shadow dependency package"):
        with dependency_impact(consumer, dependency):
            pytest.fail("accepted ambiguous import ownership")


def test_dependency_requires_declared_import_roots(pair: tuple[Path, Path, str]) -> None:
    consumer, dependency, _ = pair
    file = consumer / "pyproject.toml"
    file.write_text(file.read_text().replace('pythonpath = ["src"]', 'pythonpath = ["other"]'))
    with pytest.raises(ImpactGitError, match="declare src as its Python import root"):
        with dependency_impact(consumer, dependency):
            pytest.fail("accepted an undeclared consumer import root")


def test_dependency_impact_follows_consumer_tests_to_both_source_states(
    pair: tuple[Path, Path, str], release_core: Path
) -> None:
    consumer, dependency, original_pin = pair
    _write(
        consumer, "archkeel.toml", '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = ""\n'
    )
    _write(dependency, "test_pkg/edited.py", "def touched():\n    return 1\n")
    pinned = _commit(dependency)
    manifest = consumer / "pyproject.toml"
    content = manifest.read_text()
    manifest.write_text(content.replace(original_pin, pinned))
    _write(
        consumer,
        "src/other.py",
        "from test_pkg.edited import touched\n\ndef other():\n    return touched()\n",
    )
    _write(
        consumer,
        "tests/test_other.py",
        "from other import other\n\ndef test_other():\n    other()\n",
    )
    (dependency / "test_pkg/old.py").unlink()
    _write(dependency, "test_pkg/edited.py", "def touched():\n    return 2\n")

    with ExitStack() as lease:
        tools = open_code_tools(
            ProjectRoot.of(consumer, None), release_core, False, dependency, lease
        )
        result = tools.change_impact("dependency", limit=100)
        first = tools.change_impact("dependency", tests_only=True, limit=1)
        (dependency / "src").mkdir()
        (dependency / "test_pkg").rename(dependency / "src/test_pkg")
        project = dependency / "pyproject.toml"
        project.write_text(project.read_text() + 'python-source = "src"\n')
        moved = tools.change_impact("dependency", tests_only=True)
        assert moved["after"]["snapshot"] == first["after"]["snapshot"]
        assert moved["analysis"] != first["analysis"]
        assert any(
            row["side"] == "after"
            and row["changed_definition"]["location"]["path"] == "src/test_pkg/edited.py"
            for row in moved["items"]
        )
        with pytest.raises(ValueError, match="arguments changed"):
            tools.change_impact("dependency", tests_only=True, cursor=first["next_cursor"])

    assert result["before"]["revision"] == pinned
    assert result["after"]["revision"] == "working-tree"
    assert result["pinned_version"] == "1.0rc7"
    assert result["next_cursor"] is None
    symbols = {
        (item["side"], item["symbol"]["name"].rsplit(".", 1)[-1]): item
        for item in result["items"]
        if item["role"] != "file"
    }
    assert ("after", "removed") not in symbols
    assert ("after", "test_run") not in symbols
    for side, edited, test, source, test_file, wrapper_file in (
        ("before", "removed", "test_run", "test_pkg/old.py", "test_app.py", "app.py"),
        ("before", "touched", "test_other", "test_pkg/edited.py", "test_other.py", "other.py"),
        ("after", "touched", "test_other", "test_pkg/edited.py", "test_other.py", "other.py"),
    ):
        seed = symbols[side, edited]
        assert seed["role"] == "seed"
        assert seed["symbol"]["location"]["repository"] == str(dependency)
        assert seed["symbol"]["location"]["path"] == source

        caller = symbols[side, test]
        assert caller["symbol"]["is_test"] is True
        assert caller["symbol"]["location"]["repository"] == str(consumer)
        assert caller["role"] == "caller"
        first, second = caller["calls"]
        assert first["caller"] == caller["symbol"]["id"]
        assert first["callee"] == second["caller"]
        assert second["callee"] == seed["symbol"]["id"]
        assert [
            (step["locations"][0]["repository"], step["locations"][0]["path"])
            for step in (first, second)
        ] == [
            (str(consumer), f"tests/{test_file}"),
            (str(consumer), f"src/{wrapper_file}"),
        ]


def test_dependency_worktree_cannot_change_during_analysis(pair: tuple[Path, Path, str]) -> None:
    consumer, dependency, _ = pair
    with pytest.raises(ImpactGitError, match="dependency worktree changed during analysis"):
        with dependency_impact(consumer, dependency):
            _write(dependency, "test_pkg/new.py", "def later():\n    return 3\n")


def test_code_session_scans_only_the_requested_scope(
    pair: tuple[Path, Path, str], release_core: Path, tmp_path: Path
) -> None:
    consumer, dependency, pinned = pair
    (dependency / "test_pkg/old.py").unlink()
    _write(
        consumer, "archkeel.toml", '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = ""\n'
    )
    # An unrelated build output makes a full discovery scan exceed the Core budget.
    with (consumer / "build.bin").open("wb") as stream:
        stream.truncate((1 << 30) + 1)
    _write(consumer, ".gitignore", "build.bin\n")

    async def drive() -> None:
        async with client_for(
            consumer, tmp_path / "cache", "--code", "--dependency-root", str(dependency)
        ) as client:
            info = (
                await client.call_tool("session_info", {"expected_root": str(consumer)})
            ).structured_content
            assert info["session_mode"] == "code" and info["worktree_match"]
            assert info["capabilities"]["code_analysis"] and info["snapshot_id"] is None
            mismatch = (
                await client.call_tool("session_info", {"expected_root": str(dependency)})
            ).structured_content
            assert (
                not mismatch["worktree_match"]
                and mismatch["worktree_diagnostic"]["code"] == "wrong_worktree"
            )
            assert "verdict" not in info["available_tools"]
            assert "contract_edit" not in info["available_tools"]
            result = (
                await client.call_tool("change_impact", {"mode": "dependency"})
            ).structured_content
            assert result["before"]["revision"] == pinned
            assert any(
                r.get("side") == "before" and r["symbol"]["is_test"] for r in result["items"]
            )
            graph = (
                await client.call_tool("compare_graphs", {"mode": "dependency", "kinds": ["node"]})
            ).structured_content
            assert graph["base_revision"] == pinned
            assert any(
                item["node"]["path"].endswith("test_pkg/old.py")
                and item["node"]["name"].endswith(".removed")
                and item["before"]
                and not item["after"]
                for item in graph["items"]
            )
            args = {"mode": "dependency", "tests_only": True}
            focused = (await client.call_tool("change_impact", args)).structured_content
            assert focused["files"] == 1
            assert focused["before"]["affected_tests"] == 1
            assert focused["after"]["affected_tests"] == 0
            (test,) = focused["items"]
            assert test["symbol"]["location"]["repository"] == str(consumer)
            assert test["changed_definition"]["location"]["repository"] == str(dependency)
            assert test["changed_definition"]["name"].endswith(".removed")
            for side in ("before", "after"):
                assert focused[side]["snapshot"] == result[side]["snapshot"]
            _write(dependency, "test_pkg/old.py", "def removed():\n    return 2\n")
            changed = (await client.call_tool("change_impact", args)).structured_content
            assert changed["before"]["snapshot"] == result["before"]["snapshot"]
            assert changed["after"]["snapshot"] != result["after"]["snapshot"]
            assert changed["after"]["affected_tests"] == 1
            _write(consumer, "tests/test_app.py", "def test_idle():\n    pass\n")
            idle = (await client.call_tool("change_impact", args)).structured_content
            assert idle["items"] == []
            for side in ("before", "after"):
                assert idle[side]["snapshot"] != changed[side]["snapshot"]
            refused = await client.call_tool("code_search", {"text": "run"}, raise_on_error=False)
            assert refused.is_error and "work budget" in refused.content[0].text

    asyncio.run(drive())


@pytest.mark.parametrize(
    ("replacement", "expected"),
    [
        ('version = "1.0rc0"', "does not match consumer pin"),
        ('dynamic = ["version"]', "dynamic version without release proof"),
    ],
)
def test_dependency_requires_proof_for_the_pinned_release(
    pair: tuple[Path, Path, str], replacement: str, expected: str
) -> None:
    consumer, dependency, pin = pair
    manifest = dependency / "pyproject.toml"
    manifest.write_text(manifest.read_text().replace('version = "1.0rc7"', replacement))
    revision = _commit(dependency)
    consumer_manifest = consumer / "pyproject.toml"
    consumer_manifest.write_text(consumer_manifest.read_text().replace(pin, revision))
    with pytest.raises(ImpactGitError, match=expected):
        with dependency_impact(consumer, dependency):
            pytest.fail("accepted unverified producer version")
