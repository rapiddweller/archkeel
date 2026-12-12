# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Real scan requests through the product entry, with the Python decision packages blocked."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from core_support import HONEST, SUFFIX, case_root
from test_cli_core_only import GUARD, ROOT
from v6_projects import project


def command(
    binary: Path,
    root: Path | None,
    *flags: str,
    cwd: Path | None = None,
    verb: str = "validate",
    timeout: int = 60,
) -> subprocess.CompletedProcess[str]:
    guard = GUARD.replace(
        "from archkeel.cli import main",
        "from pathlib import Path\nfrom archkeel.cli import core_only\n"
        f"core_only.locate_core = lambda: Path({str(binary)!r})\nfrom archkeel.cli import main",
    )
    return subprocess.run(
        [
            sys.executable,
            "-c",
            guard,
            verb,
            *([] if root is None else ["--root", str(root)]),
            *flags,
        ],
        env={**os.environ, "PYTHONPATH": str(ROOT / "src")},
        capture_output=True,
        text=True,
        check=False,
        timeout=timeout,
        cwd=cwd,
    )


@pytest.mark.usefixtures("typescript_compiler")
def test_discovery_without_contract_and_verification_refusal(release_core: Path) -> None:
    with case_root(HONEST) as root:
        (root / ".archkeel.json").rename(root / "unused-contract.json")
        request = {
            "protocol": "archkeel-core-scan-2",
            "mode": "discovery",
            "root": str(root),
            "config": "archkeel.toml",
            "explorer": True,
        }
        discovery = subprocess.run(
            [str(release_core), "scan"],
            input=json.dumps(request),
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        frame = json.loads(discovery.stdout)["frame"]
        assert discovery.returncode == 0
        assert frame["mode"] == "discovery" and frame["outcome"] == "completed"
        assert frame["explorer"][0]["files"]
        assert "status" not in frame and "rules" not in frame
        verification = command(release_core, root, "--no-init", "--json")
        result = json.loads(verification.stdout)
        assert verification.returncode != 0
        assert result["outcome"] == "command_refused"
        assert result["status"] is None


@pytest.mark.parametrize(
    "verb,form",
    [
        ("validate", "--text"),
        ("validate", "--json"),
        ("report", "--text"),
        ("report", "--json"),
        ("validate", "--core-only"),
        ("report", "--core-only"),
        ("check", "--json"),
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_a_real_pass_has_no_python_collector_ir_or_checker(
    built: Path, verb: str, form: str
) -> None:
    with case_root(HONEST) as root:
        done = command(built / f"archkeel-core{SUFFIX}", root, form, verb=verb)
    assert done.returncode == (2 if verb == "check" else 0), done.stdout + done.stderr
    assert "Traceback" not in done.stderr
    assert "not ported" in done.stdout if verb == "check" else "PASS" in done.stdout


@pytest.mark.usefixtures("typescript_compiler")
def test_a_real_failure_names_its_edge_and_source_location(built: Path) -> None:
    with case_root(HONEST) as root:
        (root / "src/a/a.ts").write_text(
            'import type { T } from "../b/t";\nexport const a: T = 1;\n'
        )
        done = command(built / f"archkeel-core{SUFFIX}", root, "--text")
    assert done.returncode == 1, done.stdout + done.stderr
    for text in ("REQUIRES", "app.src.a.a.ts -> app.src.b.t.ts", "src/a/a.ts:1"):
        assert text in done.stdout


@pytest.mark.usefixtures("typescript_compiler")
def test_an_unknown_source_gap_names_its_collector_cause_and_file(built: Path) -> None:
    with case_root(HONEST) as root:
        (root / "src/b/t.ts").write_text("export type T = ;\n")
        done = command(built / f"archkeel-core{SUFFIX}", root, "--text")
    assert done.returncode == 3, done.stdout + done.stderr
    assert "src/b/t.ts" in done.stdout
    assert "Coverage gaps (not violations)" in done.stdout


@pytest.mark.usefixtures("typescript_compiler")
def test_file_size_keeps_a_failure_beside_a_missing_input(core_binary: Path) -> None:
    with case_root(HONEST) as root:
        contract_path = root / ".archkeel.json"
        contract = json.loads(contract_path.read_text())
        contract["rules"].append(
            {
                "id": "FILE-SIZE",
                "kind": "file_size",
                "source": {
                    "include": ["extra/**/*.css", "extra/**/*.dart"],
                    "exclude": ["extra/vendor/**"],
                },
                "max_lines": 2,
                "rationale": "Keep each file at two physical lines.",
                "provenance": ["README.md"],
                "decided_by": "architect",
            }
        )
        contract_path.write_text(json.dumps(contract))
        (root / "extra/vendor").mkdir(parents=True)
        (root / "extra/vendor/big.css").write_bytes(b"x\n" * 3)
        (root / ".gitignore").write_text("extra/ignored.dart\nextra/generated/site.css\n")
        (root / "extra/ignored.dart").write_bytes(b"x\n" * 3)
        site = root / "extra/generated/site.css"
        site.parent.mkdir()
        site.write_bytes("a\r\nb\u2028".encode())
        subprocess.run(["git", "add", "-f", "extra/generated/site.css"], cwd=root, check=True)

        passed = command(core_binary, root, "--json")
        frame = json.loads(passed.stdout)["frame"]
        assert frame["rules"]["FILE-SIZE"] == ["file_size", "PASS"], passed.stdout
        assert frame["rules"]["REQUIRES"][1] == "PASS"
        assert frame["file_sizes"]["FILE-SIZE"]["lines"] == {"extra/generated/site.css": 2}

        (root / "extra/bad.dart").write_bytes(b"\xff")
        missing = command(core_binary, root, "--json")
        frame = json.loads(missing.stdout)["frame"]
        assert frame["rules"]["FILE-SIZE"][1] == "UNKNOWN", missing.stdout
        assert "extra/bad.dart" in frame["explained"]["FILE-SIZE"]

        site.write_bytes("a\r\nb\u2028c".encode())
        test = root / "extra/test/new.dart"
        test.parent.mkdir()
        test.write_bytes(b"x\n" * 3)
        unreadable = ["extra/bad.dart"]
        for index in range(100):
            path = f"extra/test/unreadable-{index:03}.dart"
            (root / path).write_bytes(b"\xff")
            unreadable.append(path)
        failed = command(core_binary, root, "--json")
        assert failed.returncode == 1, failed.stdout + failed.stderr
        frame = json.loads(failed.stdout)["frame"]
        assert frame["rules"]["FILE-SIZE"][1] == "FAIL"
        assert frame["file_sizes"]["FILE-SIZE"]["unreadable"] == unreadable
        assert len(frame["rule_holds"]["FILE-SIZE"]) == len(unreadable)
        audit = frame["explain"]["audit"]
        assert audit["total"] == len(unreadable)
        assert [len(page) for page in audit["pages"]] == [100, 1]
        assert all(row["rule"] == "FILE-SIZE" for page in audit["pages"] for row in page)
        assert "extra/test/unreadable-099.dart" in audit["pages"][-1][0]["blocker"]
        assert {row["source"]: row["line_count"] for row in frame["details"]["FILE-SIZE"]} == {
            "extra/generated/site.css": 3,
            "extra/test/new.dart": 3,
        }
        assert "FILE-SIZE" not in frame.get("rule_windows", {})


@pytest.mark.parametrize("language", ["python"])
def test_a_supported_profile_with_no_source_stays_undecided(built: Path, language: str) -> None:
    with case_root(HONEST) as root:
        (root / "archkeel.toml").write_text(
            f'[scan]\nlanguage = "{language}"\nroots = ["src"]\nnamespace = "app"\n'
        )
        done = command(built / f"archkeel-core{SUFFIX}", root, "--json")
    assert done.returncode == 3, done.stdout + done.stderr
    result = json.loads(done.stdout)
    assert result["frame"]["self_test"]["collect"]["request"]["resolver"]["language"] == language
    assert result["status"] == "UNKNOWN"
    assert "refused" not in result["frame"]["self_test"]["contract"]


def test_a_dart_scan_of_a_tree_without_dart_sources_is_unknown(built: Path) -> None:
    # AD-468: the core collects Dart. A tree without a package and sources is UNKNOWN by name.
    with case_root(HONEST) as root:
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage = "dart"\nroots = ["src"]\nnamespace = "app"\n'
        )
        done = command(built / f"archkeel-core{SUFFIX}", root, "--json")
    assert done.returncode == 3, done.stdout + done.stderr
    assert "no pubspec.yaml at the snapshot root" in done.stdout
    frame = json.loads(done.stdout)["frame"]
    # No rule reads PASS, and the counter of PASS rules is zero (the counter key is named `PASS`).
    assert frame["rules"] and all(row[1] != "PASS" for row in frame["rules"].values())
    assert frame["verification"]["counts"]["PASS"] == 0


@pytest.mark.parametrize("grant", [False, True])
def test_zero_decided_rules_stay_unknown_and_nonzero(
    release_core: Path, tmp_path: Path, grant: bool
) -> None:
    """A tree without a rule decides nothing: UNKNOWN with `no_decided_rule`, never PASS.

    A grant (`requires`) is no rule. `allowed_dependency` is removed in 5.0 (see
    `test_cli_v6_removed_rule_kinds.py`), so a declaration of the old form is a refusal.
    """
    nodes = {"src/app/a": _node("a"), "src/app/b": _node("b")}
    if grant:
        nodes["src/app/a"]["requires"] = [
            {"component": "b", "rationale": "Use it.", "through": [], "modules": ["app.b"]}
        ]
        nodes["src/app/b"]["modules"] = ["app.b"]
    files = {
        "src/app/__init__.py": "",
        "src/app/a/__init__.py": "x = 1\n",
        "src/app/b/__init__.py": "y = 1\n",
    }
    root = project(tmp_path, "python", files, rules=[], nodes=nodes)
    done = command(release_core, root, "--json")
    assert done.returncode == 3, done.stdout + done.stderr
    result = json.loads(done.stdout)
    assert result["status"] == "UNKNOWN"
    assert any(gap["kind"] == "no_decided_rule" for gap in result["gaps"])


def _node(identifier: str) -> dict:
    return {"schema": "archkeel-contract-6", "id": identifier, "responsibilities": ["Own it."]}


def test_a_mount_reference_is_refused_by_name(built: Path) -> None:
    with case_root(HONEST) as root:
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text())
        contract["inside"] = "inside.json"
        path.write_text(json.dumps(contract))
        done = command(built / f"archkeel-core{SUFFIX}", root, "--json")
    assert done.returncode == 2, done.stdout + done.stderr
    # A mount reference is no field of a v6 node: it is refused by name, with no frame.
    assert "unknown field `inside`" in done.stdout
    result = json.loads(done.stdout)
    assert result["outcome"] == "command_refused"
    assert "frame" not in result


@pytest.mark.usefixtures("typescript_compiler")
def test_subdirectory_and_selected_config_use_the_repository_root(built: Path) -> None:
    with case_root(HONEST) as root:
        config = root / "selected.toml"
        config.write_bytes((root / "archkeel.toml").read_bytes())
        nested = root / "subdirectory"
        nested.mkdir()
        # AD-776: a relative --config is read from the current folder.
        done = command(
            built / f"archkeel-core{SUFFIX}",
            None,
            "--config",
            f"../{config.name}",
            "--json",
            cwd=nested,
        )
        assert done.returncode == 0, done.stdout + done.stderr
        derived = json.loads(done.stdout)["frame"]["self_test"]["collect"]["request"]
        assert derived["snapshot"]["root"] == str(root)
        assert derived["snapshot"]["dirty"] is True


@pytest.mark.usefixtures("typescript_compiler")
def test_an_explicit_project_root_inside_a_repository_keeps_its_own_config(built: Path) -> None:
    with case_root(HONEST) as root:
        project = root / "project"
        project.mkdir()
        for name in (
            "src",
            "archkeel.toml",
            "tsconfig.json",
            ".archkeel.json",
            "README.md",
        ):
            source = root / name
            if source.is_dir():
                shutil.copytree(source, project / name)
            else:
                shutil.copy2(source, project / name)
        done = command(built / f"archkeel-core{SUFFIX}", project, "--json")
        assert done.returncode == 0, done.stdout + done.stderr
        snapshot = json.loads(done.stdout)["frame"]["self_test"]["collect"]["request"]["snapshot"]
        assert snapshot["root"] == str(project)
        assert snapshot["dirty"] is True


def test_an_explicit_project_outside_any_repository_refuses(built: Path, tmp_path: Path) -> None:
    project = tmp_path / "project"
    with case_root(HONEST) as root:
        shutil.copytree(root, project, ignore=shutil.ignore_patterns(".git"))
    done = command(built / f"archkeel-core{SUFFIX}", project, "--json")
    assert done.returncode == 2, done.stdout + done.stderr
    assert "git head" in done.stdout and "is in no Git repository" in done.stdout


def test_an_unreadable_config_names_no_contract_parse_gap(built: Path) -> None:
    with case_root(HONEST) as root:
        done = command(built / f"archkeel-core{SUFFIX}", root, "--config", "missing.toml", "--json")
    assert done.returncode == 2, done.stdout + done.stderr
    assert "cannot read missing.toml" in done.stdout
    assert "invalid contract" not in done.stdout
    # AD-735: the refusal carries no frame, so it holds no contract parse row.
    assert json.loads(done.stdout)["outcome"] == "command_refused"


@pytest.mark.parametrize("verb", ["validate", "report"])
@pytest.mark.usefixtures("typescript_compiler")
def test_unknown_keeps_native_fail_when_another_rule_is_unknown(release_core, verb):
    with case_root(HONEST) as root:
        (root / "src/a/a.ts").write_text(
            'import type { T } from "../b/t";\nexport const a: T = 1;\n'
        )
        (root / "src/b/unrelated.ts").write_text("export type T = ;\n")
        done = command(release_core, root, "--json", verb=verb)
        result = json.loads(done.stdout)
        assert done.returncode == result["exit_code"] == 1
        assert result["status"] == "FAIL"
        counts = result["frame"]["verification"]["counts"]
        assert counts["FAIL"] > 0 and counts["UNKNOWN"] > 0


@pytest.mark.parametrize("verb", ["validate", "report"])
@pytest.mark.usefixtures("typescript_compiler")
def test_unknown_names_a_native_unknown_without_approving_it(release_core, verb):
    with case_root(HONEST) as root:
        (root / "src/b/t.ts").write_text("export type T = ;\n")
        done = command(release_core, root, "--json", verb=verb)
        result = json.loads(done.stdout)
        assert done.returncode == result["exit_code"] == 3
        assert result["status"] == "UNKNOWN"
        assert result["frame"]["verification"]["counts"]["FAIL"] == 0
