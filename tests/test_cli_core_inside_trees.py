# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The release core serves mounted trees through the default command path."""

import hashlib
import html
import json
import os
from pathlib import Path
from time import time_ns

import pytest
from core_support import HONEST, case_root, run
from test_cli_core_only_scan import command
from v6_projects import project, rule

from archkeel.cli import core_only
from archkeel.cli.native_scan import exchange


def write(path: Path, value: dict) -> None:
    path.write_text(json.dumps(value))


def tree(root: Path) -> None:
    path = root / "architecture-contract.json"
    document = json.loads(path.read_text())
    document["components"][0]["inside"] = "inside.json"
    write(path, document)
    component = {**document["components"][0], "id": "INNER", "label": "inner"}
    component["inside"] = "deep.json"
    rule = {**document["rules"][1], "id": "INNER-ASSIGN", "source": "app.src.a"}
    write(root / "inside.json", {**document, "components": [component], "rules": [rule]})
    component = {**component, "id": "LEAF", "label": "leaf"}
    component.pop("inside")
    write(root / "deep.json", {**document, "components": [component], "rules": [rule]})


def test_html_report_keeps_tree_binding_and_lists_escaped_contract_file_identity(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with case_root(HONEST) as root:
        tree(root)
        leaf = 'deep<script>"&.json'
        (root / "deep.json").rename(root / leaf)
        inside = json.loads((root / "inside.json").read_text())
        inside["components"][0]["inside"] = leaf
        write(root / "inside.json", inside)
        monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
        target = tmp_path / "tree.html"
        code, result = run("report", "--root", str(root), "--output", str(target))
        assert (code, result["status"], result["frame"]["status"]) == (0, "PASS", "PASS"), result
        files = result["frame"]["self_test"]["collect"]["contract_files"]
        assert files == {
            name: hashlib.sha256((root / name).read_bytes()).hexdigest()
            for name in ("architecture-contract.json", "inside.json", leaf, "README.md")
        }
        page = target.read_text()
        assert page.count(f"<h1>Verdict: {result['frame']['status']}</h1>") == 1
        identity = page.split("Request identity</summary>", 1)[1].split("</footer>", 1)[0]
        for name, digest in files.items():
            assert html.escape(name, quote=True) in identity
            assert digest in identity
        # AD-496: the page has its one theme script; the planted name adds none.
        assert page.count("<script>") == 1 and "deep<script>" not in page


@pytest.mark.parametrize("verb", ["validate", "report"])
@pytest.mark.parametrize(
    "case,status,code",
    [("pass", "PASS", 0), ("nested", "FAIL", 1), ("root", "FAIL", 1), ("unknown", "UNKNOWN", 2)],
)
def test_two_mount_levels_keep_each_verdict_and_exit(
    release_core: Path, verb: str, case: str, status: str, code: int
) -> None:
    with case_root(HONEST) as root:
        tree(root)
        path = root / ("architecture-contract.json" if case == "root" else "deep.json")
        document = json.loads(path.read_text())
        if case in {"root", "nested"}:
            document["components"] = document["components"][:1] if case == "root" else []
        if case == "unknown":
            document["components"][0]["packages"] = ["app.src.a", "app.src.b"]
        write(path, document)
        for form in ("--json", "--text"):
            done = command(release_core, root, form, verb=verb)
            assert done.returncode == code, done.stdout + done.stderr
            if form == "--json":
                result = json.loads(done.stdout)
                assert result["status"] == status and result["exit_code"] == code
                if case == "pass":
                    assert result["frame"]["rules"]["a:inner:INNER-ASSIGN"][1] == "PASS"
                    assert result["frame"]["self_test"]["collect"]["contract_files"] == {
                        name: hashlib.sha256((root / name).read_bytes()).hexdigest()
                        for name in (
                            "architecture-contract.json",
                            "inside.json",
                            "deep.json",
                            "README.md",
                        )
                    }
            else:
                assert f"{verb}: {status}" in done.stdout


@pytest.mark.parametrize(
    "fault",
    [
        "outside",
        "absolute",
        "colon",
        "link",
        "directory-link",
        "outside-link",
        "cycle",
        "missing",
        "malformed",
        "bytes",
        "backslash",
        "other-case",
        "dot-prefix",
        "double-slash",
        "inner-dot",
        "trailing-slash",
    ],
)
def test_an_invalid_mount_never_gives_pass(release_core: Path, tmp_path: Path, fault: str) -> None:
    with case_root(HONEST) as root:
        tree(root)
        path = root / "inside.json"
        document = json.loads(path.read_text())
        reference = {
            "outside": "../outside.json",
            "absolute": str(tmp_path / "outside.json"),
            "colon": "unsafe:name.json",
            "backslash": "sub\\deep.json",
            "dot-prefix": "./deep.json",
            "double-slash": "a//deep.json",
            "inner-dot": "a/./deep.json",
            "trailing-slash": "deep.json/",
            "cycle": "architecture-contract.json",
        }.get(fault, "deep.json")
        document["components"][0]["inside"] = reference
        write(path, document)
        leaf = root / "deep.json"
        if fault in {"link", "directory-link", "outside-link"}:
            target = (tmp_path if fault == "outside-link" else root) / "target.json"
            target.write_bytes(leaf.read_bytes())
            leaf.unlink()
            if fault == "directory-link":
                (root / "linked").symlink_to(root, target_is_directory=True)
                document["components"][0]["inside"] = "linked/target.json"
                write(path, document)
            else:
                leaf.symlink_to(target)
        elif fault == "missing":
            leaf.unlink()
        elif fault == "other-case":
            # On a case-insensitive disk the path still opens; its resolved name differs from the
            # mount text, so the core refuses it. On a case-sensitive disk the file is missing.
            leaf.rename(root / "Deep.json")
        elif fault == "malformed":
            leaf.write_text("{")
        elif fault == "bytes":
            leaf.write_bytes(b" " * ((64 << 20) + 1))
        for verb, form in (("validate", "--json"), ("report", "--text")):
            done = command(release_core, root, form, verb=verb)
            assert done.returncode == 2, done.stdout + done.stderr
            assert "PASS" not in done.stdout
            if form == "--json":
                result = json.loads(done.stdout)
                # AD-735: a refusal has no verdict, so its status is null.
                assert result["status"] is None and result["exit_code"] == 2
                assert (
                    result.get("refusal")
                    or result["gaps"]
                    or result["frame"]["self_test"]["contract"].get("missing")
                )


@pytest.mark.parametrize("when", ["before-read", "backdated-write", "after-read", "replay"])
def test_a_nested_only_change_refuses_the_frame(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    when: str,
) -> None:
    with case_root(HONEST) as root:
        tree(root)
        monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
        # Keep HEAD and dirty unchanged across the replay.
        (root / "untracked").write_text("dirty")
        original = (root / "architecture-contract.json").read_bytes()
        saved: tuple[bytes, int] | None = None

        def changed(binary: str, kind: str, payload: bytes, **_kw) -> tuple[bytes, int]:
            nonlocal saved
            path = root / "deep.json"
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
            path = root / "deep.json"
            path.write_bytes(path.read_bytes() + b"\n")
        assert core_only.run(["validate", "--root", str(root), "--json"]) == 2
        result = json.loads(capsys.readouterr().out)
        assert result["refusal"]["kind"] == "request_mismatch"
        assert "deep.json" in result["refusal"]["message"]
        assert (root / "architecture-contract.json").read_bytes() == original


@pytest.mark.parametrize("verb", ["validate", "report"])
@pytest.mark.parametrize("changed", [False, True])
def test_a_future_mtime_keeps_the_digest_check(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    verb: str,
    changed: bool,
) -> None:
    with case_root(HONEST) as root:
        tree(root)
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
        path = root / "deep.json"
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
                assert (
                    "nested contract digest or byte limit differs: deep.json"
                    in result["refusal"]["message"]
                )
            else:
                assert result["status"] == "PASS"


ROOT_NODE = ".archkeel.json"
LEAF_NODE = "src/app/a/leaf/.archkeel.json"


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
            listed[ROOT_NODE if fault == "wrong-root" else LEAF_NODE] = "0" * 64
        elif fault == "unsafe":
            listed["../outside.json"] = "0" * 64
        else:
            path = root / LEAF_NODE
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


def test_a_tree_of_two_mount_levels_starts_one_core_process(
    release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """#1067: the core reads the inside contracts itself, so a tree is one request, not one run
    for each level (300 levels took 9.2 s when the shell sent each level again)."""
    calls: list[str] = []
    real = core_only.exchange

    def counted(binary: str, kind: str, request: bytes, **_kw) -> tuple[bytes, int]:
        calls.append(kind)
        return real(binary, kind, request)

    with case_root(HONEST) as root:
        tree(root)
        monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
        monkeypatch.setattr(core_only, "exchange", counted)
        code, result = run("validate", "--root", str(root))
    assert (code, result["status"]) == (0, "PASS"), result
    assert calls == ["scan"]
