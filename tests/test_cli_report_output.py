# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A report file keeps the verdict of the accepted core frame (AD-440)."""

from __future__ import annotations

import errno
import json
import os
import subprocess
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from frozen_native import frozen_root as frozen_root
from rust_repository import GRAPH_PAGE, component, repository, rule

from archkeel.cli import core_arguments, core_only, core_output


def project(root: Path, binary: Path, profile: str, status: str) -> Path:
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    if status == "FAIL":
        parts = (component("base", "base_crate"), component("app", "app"))
    rules = None
    if status == "UNKNOWN":
        rules = (rule("UNPORTED", "symbol_placement", source="native"),)
    # AD-466: the marked graph draws the observed edge also when no `requires` entry allows it.
    drawn = "    app --> base"
    root = repository(
        root, binary, components=parts, drawn=drawn, **({"rules": rules} if rules else {})
    )
    if profile == "typescript":
        (root / "docs/target.md").write_text(GRAPH_PAGE.format(edges="    app"))
        (root / "src").mkdir()
        (root / "src/index.ts").write_text("export const value = 1;\n")
        (root / "tsconfig.json").write_text(
            '{"compilerOptions": {"strict": true}, "include": ["src"]}'
        )
        part = component("app", "app" if status != "FAIL" else "absent")
        part["packages"] = ["app" if status != "FAIL" else "absent"]
        contract = {
            "schema_version": "2.1.0",
            "components": [part],
            "rules": list(rules or (rule("ASSIGNED", "complete_assignment", source="app"),)),
        }
        (root / "architecture-contract.json").write_text(json.dumps(contract))
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "app"\n'
            'contract = "architecture-contract.json"\n'
        )
    if status == "REFUSED":
        config = root / "archkeel.toml"
        config.write_text(
            config.read_text().replace(f'language = "{profile}"', 'language = "python"')
        )
    commit_tree(root)
    return root


def test_report_file_options_are_explicit_and_validate_stays_refused() -> None:
    options = core_arguments.parse(["report", "--output", "one.html"])
    assert options.format == "html"
    code, found = run("validate", "--output", "one.html")
    assert code == 2 and found["refusal"]["kind"] == "not_on_this_development_line"
    code, found = run("report", "--format", "html")
    assert code == 2 and found["refusal"]["kind"] == "invalid_input"


def test_a_report_without_topology_names_the_core_refusal(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "empty-git"
    root.mkdir()
    (root / "src").mkdir()
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    (root / "architecture-contract.json").write_text("{}")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nnamespace = "app"\nroots = ["src"]\n'
        'contract = "architecture-contract.json"\n'
    )
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    _, scanned = run("validate", "--root", str(root))
    target = tmp_path / "report.md"
    code, refused = run(
        "report", "--root", str(root), "--output", str(target), "--format", "markdown"
    )
    assert code == 2 and not target.exists()
    reason = scanned["refusal"]["message"]
    assert "git head" in reason
    assert refused["refusal"]["message"] == f"{reason}; no report file was written"


@pytest.mark.parametrize("plant", ["symlink", "directory", "missing-parent"])
@pytest.mark.parametrize("form", ["json", "html"])
def test_unsafe_paths_refuse_without_writes(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    plant: str,
    form: str,
) -> None:
    root = repository(tmp_path / "project", release_core)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    victim = tmp_path / "victim"
    victim.write_text("keep")
    target = tmp_path / "report"
    if plant == "symlink":
        target.symlink_to(victim)
    elif plant == "directory":
        target.mkdir()
    else:
        target = target / "missing"
    code, found = run("report", "--root", str(root), "--output", str(target), "--format", form)
    assert code == 2 and found["refusal"]["kind"] == "io_error"
    assert victim.read_text() == "keep"
    assert sorted(path.name for path in tmp_path.iterdir()) == sorted(
        ["project", "victim"] + ([] if plant == "missing-parent" else ["report"])
    )


@pytest.mark.parametrize("failure", ["fsync", "replace"])
def test_a_failed_write_preserves_the_old_file_and_removes_the_temporary(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    failure: str,
) -> None:
    target = tmp_path / "report.html"
    target.write_bytes(b"old")

    def refuse(*args: object, **kwargs: object) -> None:
        raise OSError("planted failure")

    monkeypatch.setattr(core_output.os, failure, refuse)
    with pytest.raises(OSError, match="planted failure"):
        core_output.write_output(target, b"new")
    assert target.read_bytes() == b"old"
    assert list(tmp_path.iterdir()) == [target]


def test_missing_directory_handles_refuse_instead_of_using_a_weaker_write(tmp_path: Path) -> None:
    target = tmp_path / "report.html"
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_output.os, "name", "nt")
        with pytest.raises(OSError, match="directory handles"):
            core_output.write_output(target, b"never written")
    assert not target.exists()


@pytest.mark.parametrize(
    "part",
    [
        None,
        {},
        {"protocol": "old", "status": "PASS", "document": "x"},
        {"protocol": "archkeel-core-html-1", "status": "UNKNOWN", "document": "x"},
        {"protocol": "archkeel-core-html-1", "status": "PASS", "document": 42},
        {"protocol": "archkeel-core-html-1", "status": "PASS", "document": "x", "extra": True},
    ],
)
def test_old_or_forged_html_parts_refuse_before_any_file_write(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    part: object,
) -> None:
    root = repository(tmp_path / "project", release_core)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    _, real = run("report", "--root", str(root))
    frame = real["frame"]
    if part is not None:
        frame["html"] = part
    monkeypatch.setattr(core_only, "exchange", lambda *args: (json.dumps(frame).encode(), 0))
    target = tmp_path / "report.html"
    code, found = run("report", "--root", str(root), "--output", str(target))
    assert code == 2 and found["refusal"]["kind"] == "core_error"
    assert "no report file was written" in found["refusal"]["message"]
    assert not target.exists()


def test_no_accepted_frame_means_no_file(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    def dead(*args: object) -> None:
        raise core_only.CoreError("the core did not answer")

    monkeypatch.setattr(core_only, "exchange", dead)
    target = tmp_path / "report.html"
    code, found = run("report", "--root", str(tmp_path), "--output", str(target))
    assert code == 2 and "no report file was written" in found["refusal"]["message"]
    assert not target.exists()


def test_an_invalid_utf8_name_cannot_publish_a_success_page(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    root = repository(tmp_path / "project", release_core)
    try:
        descriptor = os.open(
            os.fsencode(root) + b"/crates/app/src/<script>\xff.rs", os.O_CREAT | os.O_WRONLY, 0o600
        )
    except OSError as error:
        if error.errno == errno.EILSEQ:
            pytest.skip("this filesystem refuses invalid UTF-8 file names")
        raise
    os.close(descriptor)
    commit_tree(root)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "report.html"
    code, found = run("report", "--root", str(root), "--output", str(target))
    assert code == 2, found
    assert "<h1>Verdict: UNKNOWN</h1>" in target.read_text()
    # AD-496: the page holds one bare theme script. The Explorer scripts carry attributes (CSP
    # hashes), so the bare `<script>` tag is the one that a file name could add.
    document = target.read_text()
    assert document.count("<script>") == 1
    assert "<script>\ufffd" not in document and "<script>\xff" not in document


@pytest.mark.parametrize(
    ("target", "message"),
    [
        ("", "must name a file"),
        (".", "must name a file"),
        ("-", "standard output is not a file target; omit --output"),
    ],
)
def test_non_file_targets_refuse_before_the_core_starts(
    monkeypatch: pytest.MonkeyPatch,
    target: str,
    message: str,
) -> None:
    def no_core() -> Path:
        pytest.fail("an invalid output target must refuse before binary lookup")

    monkeypatch.setattr(core_only, "locate_core", no_core)
    code, found = run("report", "--output", target)
    assert code == 2 and found["refusal"]["kind"] == "invalid_input"
    assert message in found["refusal"]["message"]
