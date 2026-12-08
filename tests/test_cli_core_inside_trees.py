# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The release core serves a tree of nested contract nodes through the default command path.

Not claimed (mounts are retired): the verdict and exit of a mount at two levels, and an invalid
mount reference (`inside` with an absolute, escaping, colon, backslash, dotted or cyclic path).
A nested node is found by its directory, so it has no reference to spell. The faults of a node
file stay: a malformed file, a file over the byte limit and a link are refused below.
"""

import hashlib
import html
import json
import os
import subprocess
from pathlib import Path
from time import time_ns

import pytest
from core_support import run
from test_cli_core_only_scan import command
from v6_projects import project, rule

from archkeel.cli import core_only
from archkeel.cli.native_scan import exchange

GIT = ["git", "-c", "user.email=t@t", "-c", "user.name=t"]
ROOT_NODE = ".archkeel.json"
LEAF = "src/app/a/leaf/.archkeel.json"
FILES = {
    "src/app/__init__.py": "",
    "src/app/a/__init__.py": "x = 1\n",
    "src/app/a/leaf/__init__.py": "y = 1\n",
}
CHANGED = "the nested contract changed after the request started"
DIFFERS = "the nested contract digest or byte limit differs"
WORK_TREE = "the core frame answers another work tree state than the shell read"


def _node(name: str) -> dict:
    return {"schema": "archkeel-contract-6", "id": name, "responsibilities": ["Own."]}


def tree(tmp_path: Path) -> Path:
    """A three-level tree: the root node, the node `a` and its child `leaf`."""
    return project(
        tmp_path,
        "python",
        FILES,
        rules=[rule("ASSIGN", "complete_assignment", source="app")],
        nodes={"src/app/a": _node("a"), "src/app/a/leaf": _node("leaf")},
    )


def recommit(root: Path) -> None:
    subprocess.run([*GIT, "-C", str(root), "add", "-A"], check=True)
    subprocess.run([*GIT, "-C", str(root), "commit", "-qm", "change"], check=True)


def test_html_report_keeps_tree_binding_and_lists_escaped_contract_file_identity(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    leaf = 'lea<script>"&f'
    files = {"src/app/a/x.ts": "export const x = 1;\n", f"src/app/a/{leaf}/y.ts": "export {};\n"}
    root = project(
        tmp_path / "ts",
        "typescript",
        files,
        rules=[rule("ASSIGN", "complete_assignment", source="app")],
        nodes={"src/app/a": _node("a"), f"src/app/a/{leaf}": _node("leaf")},
    )
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "tree.html"
    code, result = run("report", "--root", str(root), "--output", str(target))
    assert (code, result["status"], result["frame"]["status"]) == (0, "PASS", "PASS"), result
    seen = result["frame"]["self_test"]["collect"]["contract_files"]
    name = f"src/app/a/{leaf}/.archkeel.json"
    assert seen[name] == hashlib.sha256((root / name).read_bytes()).hexdigest()
    page = target.read_text()
    assert page.count(f"<h1>Verdict: {result['frame']['status']}</h1>") == 1
    identity = page.split("Request identity</summary>", 1)[1].split("</footer>", 1)[0]
    for file_name, digest in seen.items():
        assert html.escape(file_name, quote=True) in identity
        assert digest in identity
    # AD-496: the page has its one theme script; the planted name adds none.
    assert page.count("<script>") == 1 and "lea<script>" not in page


def test_the_control_tree_gives_pass(release_core: Path, tmp_path: Path) -> None:
    """Control for the faults below: the same tree without a fault reads PASS."""
    done = command(release_core, tree(tmp_path / "control"), "--json")
    assert done.returncode == 0, done.stdout + done.stderr
    assert json.loads(done.stdout)["status"] == "PASS"


@pytest.mark.parametrize("fault", ["malformed", "bytes", "link", "outside-link", "directory-link"])
def test_an_invalid_node_file_never_gives_pass(
    release_core: Path, tmp_path: Path, fault: str
) -> None:
    root = tree(tmp_path / "plant")
    leaf = root / LEAF
    if fault == "malformed":
        leaf.write_text("{")
    elif fault == "bytes":
        leaf.write_bytes(b" " * ((64 << 20) + 1))
    elif fault in {"link", "outside-link"}:
        target = (tmp_path if fault == "outside-link" else root) / "target.json"
        target.write_bytes(leaf.read_bytes())
        leaf.unlink()
        leaf.symlink_to(target)
    else:
        moved = root / "src/app/a/moved"
        (root / "src/app/a/leaf").rename(moved)
        (root / "src/app/a/leaf").symlink_to(moved, target_is_directory=True)
    recommit(root)
    for verb, form in (("validate", "--json"), ("report", "--text")):
        done = command(release_core, root, form, verb=verb)
        assert done.returncode == 2, done.stdout + done.stderr
        assert "PASS" not in done.stdout
        if form == "--json":
            result = json.loads(done.stdout)
            # AD-735: a refusal has no verdict, so its status is null. A linked directory is no
            # node: the tree has no `leaf`, the scan finds a module without owner: UNKNOWN.
            expected = "UNKNOWN" if fault == "directory-link" else None
            assert result["status"] == expected and result["exit_code"] == 2


def test_a_valid_node_file_over_the_byte_bound_is_refused_by_the_bound_alone(
    release_core: Path, tmp_path: Path
) -> None:
    """A valid node padded with white space is refused only because of its size (the control passes)."""
    root = tree(tmp_path / "plant")
    leaf = root / LEAF
    node = json.dumps(_node("leaf")).encode()
    leaf.write_bytes(node + b" " * (1 << 20))
    recommit(root)
    done = command(release_core, root, "--json", verb="validate")
    assert done.returncode == 0, done.stdout + done.stderr
    leaf.write_bytes(node + b" " * ((64 << 20) + 1))
    recommit(root)
    done = command(release_core, root, "--json", verb="validate")
    assert done.returncode == 2, done.stdout + done.stderr
    message = json.loads(done.stdout)["refusal"]["message"]
    assert "over the byte or entry limit" in message, message
    assert "PASS" not in done.stdout


@pytest.mark.parametrize("when", ["before-read", "backdated-write", "after-read", "replay"])
def test_a_nested_only_change_refuses_the_frame(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    tmp_path: Path,
    when: str,
) -> None:
    root = tree(tmp_path / "plant")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    # Keep HEAD and dirty unchanged across the replay.
    (root / "untracked").write_text("dirty")
    original = (root / ROOT_NODE).read_bytes()
    saved: tuple[bytes, int] | None = None

    def changed(binary: str, kind: str, payload: bytes, **_kw) -> tuple[bytes, int]:
        nonlocal saved
        path = root / LEAF
        if when in {"before-read", "backdated-write"}:
            before = path.stat()
            path.write_bytes(path.read_bytes() + b"\n")
            if when == "backdated-write":
                os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns))
        answer = saved or exchange(binary, kind, payload)
        if when == "after-read":
            path.write_bytes(path.read_bytes() + b"\n")
        saved = answer
        return answer

    monkeypatch.setattr(core_only, "exchange", changed)
    if when == "replay":
        assert core_only.run(["validate", "--root", str(root), "--json"]) == 0
        capsys.readouterr()
        path = root / LEAF
        path.write_bytes(path.read_bytes() + b"\n")
    assert core_only.run(["validate", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["refusal"]["kind"] == "request_mismatch"
    message = result["refusal"]["message"]
    assert (DIFFERS if when == "replay" else CHANGED) in message and LEAF in message
    assert (root / ROOT_NODE).read_bytes() == original


@pytest.mark.parametrize("verb", ["validate", "report"])
@pytest.mark.parametrize("changed", [False, True])
def test_a_future_mtime_keeps_the_digest_check(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    tmp_path: Path,
    verb: str,
    changed: bool,
) -> None:
    root = tree(tmp_path / "plant")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    saved: tuple[bytes, int] | None = None

    def remembered(binary: str, kind: str, payload: bytes, **_kw) -> tuple[bytes, int]:
        nonlocal saved
        saved = exchange(binary, kind, payload)
        return saved

    monkeypatch.setattr(core_only, "exchange", remembered)
    arguments = [verb, "--root", str(root), "--json"]
    assert core_only.run(arguments) == 0
    capsys.readouterr()
    path = root / LEAF
    if changed:
        path.write_bytes(path.read_bytes() + b"\n")
        monkeypatch.setattr(core_only, "exchange", lambda *_, **_kw: saved)
    future = time_ns() + 86_400_000_000_000
    os.utime(path, ns=(future, future))
    for _ in range(2):
        assert core_only.run(arguments) == (2 if changed else 0)
        result = json.loads(capsys.readouterr().out)
        if changed:
            assert result["refusal"]["kind"] == "request_mismatch"
            # A stored frame of an older state: the frame answers another work tree state.
            assert WORK_TREE in result["refusal"]["message"]
        else:
            assert result["status"] == "PASS"


@pytest.mark.parametrize(
    "fault", ["no-list", "missing-root", "wrong-root", "wrong-nested", "unsafe", "removed", "link"]
)
def test_the_binding_refuses_incomplete_or_changed_file_identity(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    tmp_path: Path,
    fault: str,
) -> None:
    """The shell checks the digest of each contract file against the disk (AD-438, AD-466).

    A frame that lists no files, omits the root file, states a wrong digest or an unsafe name, or
    names a file that changed after the scan is refused, never read as this run's verdict.
    """
    node = lambda name: {"schema": "archkeel-contract-6", "id": name, "responsibilities": ["Own."]}  # noqa: E731
    files = {
        "src/app/__init__.py": "",
        "src/app/a/__init__.py": "x = 1\n",
        "src/app/a/leaf/__init__.py": "y = 1\n",
    }
    root = project(
        tmp_path,
        "python",
        files,
        rules=[rule("ASSIGN", "complete_assignment", source="app")],
        nodes={"src/app/a": node("a"), "src/app/a/leaf": node("leaf")},
    )
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    def planted(binary: str, kind: str, payload: bytes, **_kw) -> tuple[bytes, int]:
        stdout, code = exchange(binary, kind, payload)
        document = json.loads(stdout)
        collect = document["frame"]["self_test"]["collect"]
        listed = collect["contract_files"]
        if fault == "no-list":
            collect.pop("contract_files")
        elif fault == "missing-root":
            listed.pop(ROOT_NODE)
        elif fault in {"wrong-root", "wrong-nested"}:
            listed[ROOT_NODE if fault == "wrong-root" else LEAF] = "0" * 64
        elif fault == "unsafe":
            listed["../outside.json"] = "0" * 64
        else:
            path = root / LEAF
            path.unlink()
            if fault == "link":
                path.symlink_to(root / "src/app/a/.archkeel.json")
        return json.dumps(document).encode(), code

    monkeypatch.setattr(core_only, "exchange", planted)
    assert core_only.run(["report", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    # AD-735: a refusal has no verdict, so its status is null.
    assert result["status"] is None
    # The schema of the frame refuses a missing list before the binding reads it.
    assert result["refusal"]["kind"] == ("core_error" if fault == "no-list" else "request_mismatch")


def test_a_tree_of_nested_nodes_starts_one_core_process(
    release_core: Path, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """#1067: the core reads the nested nodes itself, so a tree is one request, not one run
    for each level (300 levels took 9.2 s when the shell sent each level again)."""
    calls: list[str] = []
    real = core_only.exchange

    def counted(binary: str, kind: str, request: bytes, **_kw) -> tuple[bytes, int]:
        calls.append(kind)
        return real(binary, kind, request)

    root = tree(tmp_path / "plant")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(core_only, "exchange", counted)
    code, result = run("validate", "--root", str(root))
    assert (code, result["status"]) == (0, "PASS"), result
    assert calls == ["scan"]
