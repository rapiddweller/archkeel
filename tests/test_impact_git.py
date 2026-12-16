# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

import subprocess
from pathlib import Path

import pytest

from archkeel.explorer.code.impact_scope import stage_local_lock
from archkeel.explorer.source.impact_git import (
    EmptyHunk,
    FileChange,
    ImpactGitError,
    prepare_impact,
)


def _git(repo: Path, *args: str) -> str:
    return subprocess.check_output(
        ["git", "-C", str(repo), *args], stderr=subprocess.PIPE, text=True
    ).strip()


def _commit(repo: Path, name: str) -> str:
    _git(repo, "add", "--all")
    _git(repo, "-c", "commit.gpgSign=false", "commit", "-qm", name)
    return _git(repo, "rev-parse", "HEAD")


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    _git(tmp_path, "init", "--template=", "-q", "-b", "target")
    _git(tmp_path, "config", "user.name", "Impact test")
    _git(tmp_path, "config", "user.email", "test@localhost")
    (tmp_path / ".gitignore").write_text("*.ignored\n")
    (tmp_path / "edit.py").write_text("same\nold\nsame\nremove\n")
    (tmp_path / "delete.py").write_text("remove\nall\n")
    (tmp_path / "rename.py").write_text("move\n")
    _commit(tmp_path, "base")
    return tmp_path


def test_local_includes_staged_unstaged_and_new_paths(repo: Path) -> None:
    base = _git(repo, "rev-parse", "HEAD")
    (repo / "edit.py").write_text("same\nstaged\nsame\nremove\n")
    _git(repo, "add", "edit.py")
    (repo / "edit.py").write_text("same\nworking\nsame\n")
    (repo / "delete.py").unlink()
    (repo / "rename.py").rename(repo / "renamed.py")
    (repo / "new\tfile.py").write_text("one\ntwo")
    (repo / "invisible.ignored").write_text("unknown\n")
    status = _git(repo, "status", "--porcelain")
    with prepare_impact(repo) as snapshot:
        assert snapshot.before_id == base
        assert snapshot.after_id == "working-tree"
        assert snapshot.after_root == repo.resolve()
        assert (snapshot.before_root / "edit.py").read_text() == "same\nold\nsame\nremove\n"
        assert snapshot.changes == (
            FileChange("delete.py", None, ((1, 2),), (), "deleted"),
            FileChange(
                "edit.py",
                "edit.py",
                ((2, 2), (4, 4)),
                ((2, 2),),
                "modified",
                after_empty=(EmptyHunk(3, 4),),
            ),
            FileChange(None, "new\tfile.py", (), ((1, 2),), "added"),
            FileChange("rename.py", "renamed.py", (), (), "renamed"),
        )
    assert not snapshot.before_root.exists()
    assert _git(repo, "status", "--porcelain") == status


def test_branch_and_mr_compare_the_same_base_with_distinct_heads(repo: Path) -> None:
    base = _git(repo, "rev-parse", "HEAD")
    _git(repo, "switch", "-qc", "feature")
    (repo / "submitted.py").write_text("submitted\n")
    submitted = _commit(repo, "feature")
    _git(repo, "switch", "-q", "target")
    (repo / "target-only.py").write_text("target\n")
    _commit(repo, "target")
    _git(repo, "switch", "-q", "feature")
    (repo / "later.py").write_text("later\n")
    with prepare_impact(repo, mode="branch", target="target") as branch:
        assert branch.before_id == base
        assert [change.after_path for change in branch.changes] == ["later.py", "submitted.py"]
    with prepare_impact(repo, mode="mr", target="target", head=submitted) as mr:
        assert mr.before_id == base
        assert mr.after_id == submitted
        assert [change.after_path for change in mr.changes] == ["submitted.py"]
        assert (mr.after_root / "submitted.py").read_text() == "submitted\n"
        assert not (mr.after_root / "later.py").exists()
        assert not (mr.after_root / "target-only.py").exists()


def test_version_requires_a_pinned_commit_and_compares_local_files(repo: Path) -> None:
    pinned = _git(repo, "rev-parse", "HEAD")
    (repo / "committed.py").write_text("committed\n")
    _commit(repo, "next")
    (repo / "local.py").write_text("local\n")
    with prepare_impact(repo, mode="version", commit=pinned[:12]) as result:
        assert result.before_id == pinned
        assert [change.after_path for change in result.changes] == ["committed.py", "local.py"]
    with pytest.raises(ImpactGitError, match="pinned commit ID"):
        with prepare_impact(repo, mode="version", commit="target"):
            pytest.fail("accepted a moving ref")


def test_pinned_snapshot_uses_raw_blobs_without_running_filters(repo: Path) -> None:
    (repo / ".gitattributes").write_text("edit.py export-ignore filter=custom\n")
    _commit(repo, "attrs")
    before = (repo / "edit.py").read_bytes()
    marker = repo / "filter-ran"
    _git(repo, "config", "filter.custom.clean", f"touch '{marker}'; cat")
    _git(repo, "config", "filter.custom.smudge", f"touch '{marker}'; cat")
    (repo / "edit.py").write_bytes(before + b"changed\n")
    with prepare_impact(repo) as result:
        assert not marker.exists()
        assert (result.before_root / "edit.py").read_bytes() == before
        assert result.changes[0].after_ranges == ((5, 5),)


def test_pinned_snapshot_does_not_restore_links(repo: Path, tmp_path: Path) -> None:
    outside = tmp_path.parent / f"{tmp_path.name}-outside"
    outside.mkdir()
    (outside / "outside.py").write_text("must not scan\n")
    (repo / "external").symlink_to(outside, target_is_directory=True)
    _commit(repo, "link")
    with prepare_impact(repo) as result:
        assert not (result.before_root / "external").is_symlink()
        assert not (result.before_root / "external").exists()
        assert result.changes == ()


def test_uninitialized_submodule_uses_index_gitlink(repo: Path) -> None:
    base = _git(repo, "rev-parse", "HEAD")
    _git(repo, "update-index", "--add", "--cacheinfo", f"160000,{base},vendor")
    _git(repo, "-c", "commit.gpgSign=false", "commit", "-qm", "record gitlink")
    changed = _git(repo, "rev-parse", "HEAD")
    (repo / "vendor").mkdir()
    with prepare_impact(repo) as result:
        assert result.changes == ()
        assert not (result.before_root / "vendor").exists()
    _git(repo, "update-index", "--cacheinfo", f"160000,{changed},vendor")
    with prepare_impact(repo) as result:
        assert result.changes == (FileChange("vendor", "vendor", (), (), "modified"),)


def test_multi_file_hunks_keep_the_right_source(repo: Path) -> None:
    # Git sorts the generated 10 before 2. File contents can resemble headers.
    for index in range(14):
        (repo / f"case {index:02}.py").write_bytes(b"same\n" * index + b"old\n")
    _commit(repo, "many inputs")
    for index in range(14):
        (repo / f"case {index:02}.py").write_bytes(
            b"same\n" * index + b"diff --git before/1 after/1\n@@ -3 +8 @@"
        )
    (repo / "binary").write_bytes(b"\0bytes")
    (repo / "empty").write_bytes(b"")
    with prepare_impact(repo) as snapshot:
        binary, *files, empty = snapshot.changes
        assert binary == FileChange(None, "binary", (), (), "added")
        assert empty == FileChange(None, "empty", (), (), "added")
        assert len(files) == 14
        for index, change in enumerate(files):
            assert change.before_path == change.after_path == f"case {index:02}.py"
            assert change.before_ranges == ((index + 1, index + 1),)
            assert change.after_ranges == ((index + 1, index + 2),)


def test_insertion_retains_the_gap_on_the_old_side(repo: Path) -> None:
    (repo / "edit.py").write_text("same\nold\ninsert\nsame\nremove\n")
    with prepare_impact(repo) as snapshot:
        assert snapshot.changes == (
            FileChange(
                "edit.py",
                "edit.py",
                (),
                ((3, 3),),
                "modified",
                before_empty=(EmptyHunk(2, 3),),
            ),
        )


def test_local_source_diff_pins_only_an_unchanged_cargo_workspace(
    repo: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    (repo / ".gitignore").write_text("/Cargo.lock\n")
    manifest = repo / "Cargo.toml"
    manifest.write_text("[workspace]\n")
    _commit(repo, "library")
    (repo / "Cargo.lock").write_text("version = 3\n")
    (repo / "src.rs").write_text("fn main() {}\n")
    with prepare_impact(repo) as diff:
        assert stage_local_lock(diff)
        assert (diff.before_root / "Cargo.lock").read_text() == "version = 3\n"
        assert [change.after_path for change in diff.changes] == ["src.rs"]
    manifest.write_text('[workspace]\nmembers = ["other"]\n')
    with prepare_impact(repo) as diff:
        assert not stage_local_lock(diff)
        assert not (diff.before_root / "Cargo.lock").exists()
