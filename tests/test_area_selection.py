# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-674: the PR tier selects test areas from the changed paths, and no area may run empty."""

import os
import subprocess
from pathlib import Path

import pytest

from tools.areas import AREAS, area_of, areas_of_change, parallel_areas, rust_checks

ROOT = Path(__file__).parents[1]


@pytest.mark.parametrize("cli_selection", ["run", "no matching paths"])
def test_parallel_area_jobs_replace_the_base_area_tests(
    tmp_path: Path, cli_selection: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delenv("PR_PARALLEL", raising=False)
    calls = tmp_path / "calls"
    uv = tmp_path / "uv"
    uv.write_text(
        "#!/bin/sh\n"
        f'echo "$*" >> "{calls}"\n'
        'case "$*" in\n'
        f'  *"--job CLI and core"*) echo "{cli_selection}";;\n'
        '  *"tools.select_areas"*) echo "--area reports --area \\"self-check and CI\\"";;\n'
        "esac\n"
    )
    uv.chmod(0o755)
    overrides = tmp_path / "Makefile"
    overrides.write_text(".PHONY: core\ncore:\n\t@:\n")
    command = [
        "make",
        "-f",
        str(ROOT / "Makefile"),
        "-f",
        str(overrides),
        "pr-selected-test",
        f"UV={uv}",
    ]
    parallel = subprocess.run(
        [*command, "PR_PARALLEL=1"], cwd=ROOT, capture_output=True, text=True, check=False
    )
    assert parallel.returncode == 0, parallel.stderr
    assert calls.read_text().splitlines() == ["run --locked python tools/rule_catalog.py"]
    local = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
    assert local.returncode == 0, local.stderr
    assert "python -m pytest" in calls.read_text()


def test_test_file_patterns_and_an_unshared_test() -> None:
    assert areas_of_change(["tests/test_cli_help.py"]) == list(AREAS)
    assert area_of("test_collector_native_catalog.py") == "native collector evidence"
    assert area_of("test_collector_native_scaling.py") == "native collectors"
    for name in ("rust_impl_oracle", "python_first_difference"):
        assert area_of(f"test_collector_native_{name}.py") == "native impl oracle"
    assert area_of("test_collector_native_scaling_sites.py") == "native collector evidence"
    assert area_of("test_native_self_core_rows.py") == "core scans"
    assert area_of("test_cli_native_core_scan_large.py") == "core scans"
    assert area_of("test_cli_verdict_view.py") == "reports"


def test_cli_changes_keep_the_rust_and_studio_tests_in_the_gate() -> None:
    assert area_of("test_cli_native_rust_coverage.py") == "rust scans"
    assert area_of("test_explorer_mcp_hostile.py") == "reports"
    assert area_of("test_studio_ux_context_browser.py") == "reports"
    for path in ("src/studio/package.json", "src/example.toml", "schema/new.json", "fixtures/a.rs"):
        assert {
            "CLI python",
            "CLI contracts",
            "CLI mcp",
            "CLI and core",
            "core scans",
            "rust scans",
            "rust scans 2",
            "reports",
        } <= set(areas_of_change([path]))


def test_shared_test_and_tool_select_their_consumers() -> None:
    assert {"collectors", "CLI and core"} <= set(
        areas_of_change(["tests/test_collector_false_pass_sources.py"])
    )
    assert "CLI and core" in areas_of_change(["tools/fixture_tree.py"])


def test_imports_of_importers_are_followed_and_parse_errors_fail_closed(tmp_path: Path) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools/a.py").write_text("value = 1\n")
    (tmp_path / "tools/b.py").write_text("from tools.a import value\n")
    (tmp_path / "tests/test_cli_help.py").write_text("from tools.b import value\n")
    assert "CLI and core" in areas_of_change(["tools/a.py"], root=tmp_path)
    (tmp_path / "tools/b.py").write_text("invalid !\n")
    assert areas_of_change(["tools/a.py"], root=tmp_path) == list(AREAS)


@pytest.mark.parametrize(
    "loader",
    [
        "import importlib as lib\nlib.import_module('tools.a')\n",
        "from importlib import import_module as load\nload('tools.a')\n",
        "__import__('tools.a')\n",
        "from builtins import __import__ as load\nload('tools.a')\n",
    ],
)
def test_dynamic_import_of_test_helper_selects_all_areas(tmp_path: Path, loader: str) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools/a.py").write_text("value = 1\n")
    (tmp_path / "tests/test_cli_help.py").write_text(loader)
    assert areas_of_change(["tools/a.py"], root=tmp_path) == list(AREAS)


@pytest.mark.parametrize(
    "source",
    [
        "import sys\nsys.modules['importlib'].import_module('tools.a')\n",
        "from tools.a import value\n",
    ],
)
def test_python_changes_select_all_without_visible_loader(tmp_path: Path, source: str) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools/a.py").write_text("value = 1\n")
    (tmp_path / "tests/test_collector_native_catalog.py").write_text(source)
    assert areas_of_change(["tools/a.py"], root=tmp_path) == list(AREAS)


def test_a_deleted_test_has_unknown_consumers() -> None:
    assert areas_of_change(["tests/test_collector_native_catalog.py"]) == list(AREAS)


def test_nested_conftest_selects_all_areas(tmp_path: Path) -> None:
    nested = tmp_path / "tests" / "nested"
    nested.mkdir(parents=True)
    (nested / "conftest.py").write_text("import shared\n")
    (tmp_path / "tests" / "shared.py").write_text("value = 1\n")
    (nested / "test_cli_help.py").write_text("")
    (nested / "test_cli_verdict_view.py").write_text("")
    (tmp_path / "tests" / "test_collector_native_rust_oracle.py").write_text("")
    assert areas_of_change(["tests/nested/conftest.py"], root=tmp_path) == list(AREAS)
    assert areas_of_change(["tests/shared.py"], root=tmp_path) == list(AREAS)


@pytest.mark.parametrize(
    "declaration",
    [
        "pytest_plugins = 'tools.fixture_plugin'\n",
        "pytest_plugins = ['tools.fixture_plugin']\n",
    ],
)
def test_pytest_plugin_selects_its_users(tmp_path: Path, declaration: str) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tests" / "conftest.py").write_text(declaration)
    (tmp_path / "tools" / "fixture_plugin.py").write_text("")
    (tmp_path / "tests" / "test_cli_help.py").write_text("")
    (tmp_path / "tests" / "test_collector_native_rust_oracle.py").write_text("")
    assert "native collector evidence" in areas_of_change(
        ["tools/fixture_plugin.py"], root=tmp_path
    )


def test_source_imported_by_a_plugin_selects_its_consumers(tmp_path: Path) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    package = tmp_path / "src" / "example"
    package.mkdir(parents=True)
    (package / "__init__.py").write_text("")
    (package / "helper.py").write_text("value = 1\n")
    (package / "fixture.py").write_text("from .helper import value\n")
    (tmp_path / "tests" / "conftest.py").write_text("pytest_plugins = ['tools.plugin']\n")
    (tmp_path / "tools" / "plugin.py").write_text("from example.fixture import value\n")
    (tmp_path / "tests" / "test_collector_native_rust_oracle.py").write_text("")
    assert "native collector evidence" in areas_of_change(["src/example/helper.py"], root=tmp_path)
    (package / "fixture.py").write_text("invalid !\n")
    assert areas_of_change(["src/example/helper.py"], root=tmp_path) == list(AREAS)


def test_source_imported_by_conftest_selects_the_tests_below_it(tmp_path: Path) -> None:
    nested = tmp_path / "tests" / "nested"
    nested.mkdir(parents=True)
    package = tmp_path / "src" / "example"
    package.mkdir(parents=True)
    (package / "__init__.py").write_text("")
    (package / "helper.py").write_text("value = 1\n")
    (nested / "conftest.py").write_text("from example import helper\n")
    (nested / "test_cli_verdict_view.py").write_text("")
    assert "reports" in areas_of_change(["src/example/helper.py"], root=tmp_path)
    assert "reports" in areas_of_change(["src/example/__init__.py"], root=tmp_path)


@pytest.mark.parametrize(
    "declaration",
    [
        "pytest_plugins = ['missing.plugin']\n",
        "pytest_plugins = make_plugins()\n",
    ],
)
def test_unresolved_pytest_plugins_select_all_areas(tmp_path: Path, declaration: str) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tests" / "conftest.py").write_text(declaration)
    (tmp_path / "tools" / "fixture_plugin.py").write_text("")
    assert areas_of_change(["tools/fixture_plugin.py"], root=tmp_path) == list(AREAS)


def test_pytest_entry_point_selects_users_and_unknown_provider_fails_closed(tmp_path: Path) -> None:
    (tmp_path / "tests").mkdir()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools" / "fixture_plugin.py").write_text("")
    (tmp_path / "tests" / "test_collector_native_rust_oracle.py").write_text("")
    config = tmp_path / "pyproject.toml"
    config.write_text('[project.entry-points.pytest11]\nfixture = "tools.fixture_plugin"\n')
    assert "native collector evidence" in areas_of_change(
        ["tools/fixture_plugin.py"], root=tmp_path
    )
    config.write_text('[project.entry-points.pytest11]\nfixture = "missing.plugin"\n')
    assert areas_of_change(["tools/fixture_plugin.py"], root=tmp_path) == list(AREAS)


def test_a_path_that_no_rule_names_selects_every_area() -> None:
    assert areas_of_change(["something/new.bin"]) == list(AREAS)
    assert areas_of_change(["tests/test_not_in_any_area.py"]) == list(AREAS)
    assert areas_of_change(["uv.lock"]) == list(AREAS)


def test_a_source_change_selects_the_areas_that_it_can_reach() -> None:
    for path in (
        "src/archkeel/exchange/native_scan.py",
        "Makefile",
        ".github/workflows/check.yml",
    ):
        assert areas_of_change([path]) == list(AREAS)


@pytest.mark.parametrize(
    "path",
    [
        "src/engine/report/src/html.rs",
        "src/engine/collection/collectors/python/src/lib.rs",
        "src/engine/core/src/main.rs",
    ],
)
def test_native_changes_select_the_areas_that_observe_the_affected_crates(path: str) -> None:
    assert areas_of_change([path]) == [area for area in AREAS if area != "native impl oracle"]
    assert rust_checks([path])


@pytest.mark.parametrize("path", ["src/engine/unmapped/source.rs", "new/path/config.toml"])
def test_an_unmapped_path_selects_all_areas(path: str) -> None:
    assert areas_of_change([path]) == list(AREAS)


def test_missing_cargo_evidence_selects_all_areas(tmp_path: Path) -> None:
    assert areas_of_change(
        ["src/engine/collection/collectors/python/src/lib.rs"], root=tmp_path
    ) == list(AREAS)


def test_a_manifest_change_cannot_hide_a_dependency_removed_from_the_graph() -> None:
    assert areas_of_change(["src/engine/core/Cargo.toml"]) == list(AREAS)


def test_parallel_jobs_follow_the_changed_paths() -> None:
    assert parallel_areas(["docs/readme.md"]) == ["self-check and CI"]
    assert parallel_areas(["tools/self_check_summary.py"]) == list(AREAS)
    assert parallel_areas([]) == ["self-check and CI"]
    assert not rust_checks(["docs/readme.md"])
    assert rust_checks(["src/engine/report/assets/explorer/explorer.html"])
    assert "collectors" in parallel_areas(["src/engine/model/src/direction.rs"])
    assert "CLI and core" in parallel_areas(["src/engine/collection/runner/src/lib.rs"])
    assert parallel_areas(["Makefile"]) == list(AREAS)
    assert rust_checks(["Makefile"])


@pytest.mark.parametrize("path", ["tools/rustc-facts/src/main.rs", "tools/rustc-facts/Cargo.toml"])
def test_rustc_facts_changes_run_the_native_gate_and_all_areas(path: str) -> None:
    assert areas_of_change([path]) == list(AREAS)
    assert rust_checks([path])


def test_the_area_selector_change_runs_all_areas() -> None:
    assert areas_of_change(["tools/select_areas.py"]) == list(AREAS)


def test_the_reports_area_selects_at_least_one_test() -> None:
    """The required check `Tests: reports` must run a test: an empty area passes with none."""
    tests = Path(__file__).parent
    selected = sorted(f.name for f in tests.glob("test_*.py") if area_of(f.name) == "reports")
    assert selected, "the reports area selects no test file"
    assert "test_explorer_verification_query.py" in selected


def test_split_shards_remain_in_selective_plans_and_prerequisites() -> None:
    from tools.areas import RUST_COMPILER_AREAS, STUDIO_UI_AREAS
    from tools.select_areas import plan_of_change

    for path in (
        "src/studio/src/main.tsx",
        "src/archkeel/cli/core_explorer.py",
        "schema/foo.json",
        "tools/studio_ui.py",
        "tools/foo.py",
        "fixtures/a.rs",
    ):
        areas = set(plan_of_change([path])["areas"])
        assert {"reports 2", "reports"} <= areas, path
    for path in (
        "src/studio/src/main.tsx",
        "src/archkeel/cli/core_explorer.py",
        "schema/foo.json",
        "tools/studio_ui.py",
        "fixtures/a.rs",
    ):
        areas = set(plan_of_change([path])["areas"])
        assert {"CLI python member", "CLI python"} <= areas, path
    assert area_of("test_collector_false_pass_rust_generic_callback.py") in RUST_COMPILER_AREAS
    assert area_of("test_cli_python_member_owner.py") in RUST_COMPILER_AREAS
    assert area_of("test_explorer_contract_http.py") in RUST_COMPILER_AREAS
    assert area_of("test_explorer_contract_http.py") in STUDIO_UI_AREAS
    assert area_of("test_cli_native_rust_public_binding.py") in RUST_COMPILER_AREAS
    assert area_of("test_cli_native_rust_outside_routes.py") == "rust scans"
    workflow = (ROOT / ".github" / "workflows" / "_tests.yml").read_text()
    assert "from tools.areas import RUST_COMPILER_AREAS, STUDIO_UI_AREAS, area_of" in workflow
    assert "if areas & RUST_COMPILER_AREAS:" in workflow
    assert "if areas & STUDIO_UI_AREAS:" in workflow


def test_job_selector_reports_empty_and_rejects_unknown_areas(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    from tools import select_areas

    monkeypatch.setattr(select_areas, "changed", lambda base: ["docs/readme.md"])
    assert select_areas.main(["--job", "reports", "base"]) == 0
    assert capsys.readouterr().out == "no matching paths\n"
    with pytest.raises(ValueError, match="unknown test area"):
        select_areas.main(["--job", "missing", "base"])


@pytest.mark.parametrize("area", ["reports", "self-check and CI"])
def test_tool_changes_run_each_selected_area_job(
    area: str, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    from tools import select_areas

    monkeypatch.setattr(select_areas, "changed", lambda base: ["tools/self_check_summary.py"])
    assert select_areas.main(["--job", area, "base"]) == 0
    assert capsys.readouterr().out == "run\n"


def test_a_test_session_under_make_never_builds_the_shared_core(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """#1205: with `ARCHKEEL_REQUIRE_PREBUILT` a missing core fails; it is never rebuilt."""
    import core_support

    binary = tmp_path / "archkeel-core"
    monkeypatch.delenv("ARCHKEEL_REQUIRE_PREBUILT", raising=False)
    assert core_support.prebuilt_core(binary) is None
    monkeypatch.setenv("ARCHKEEL_REQUIRE_PREBUILT", "1")
    with pytest.raises(pytest.fail.Exception, match="make core"):
        core_support.prebuilt_core(binary)
    binary.write_text("x")
    checked = []
    monkeypatch.setattr(core_support, "check_build_tree", checked.append)
    assert core_support.prebuilt_core(binary) == binary
    assert checked == [binary]
    makefile = (ROOT / "Makefile").read_text(encoding="utf-8")
    assert "ARCHKEEL_REQUIRE_PREBUILT=1 $(UV) run" in makefile
    assert "fast-test: core" in makefile and "pr-selected-test: core" in makefile


def test_a_shared_test_helper_and_the_area_table_select_every_area() -> None:
    """AD-736: they can change any area, so no area may be left out."""
    for path in (
        "tests/conftest.py",
        "tests/areas.py",
        "tools/areas.py",
        "tests/core_support.py",
        "tests/python_site_plants.py",
        "tests/rust_param_review_plants.py",
    ):
        assert areas_of_change([path]) == list(AREAS), path


def test_select_areas_reads_the_diff_without_rename_detection(tmp_path: Path) -> None:
    """AD-736: a rename of a helper lists the old and the new path, so each one selects."""
    from tools.select_areas import changed

    def run(*arguments: str) -> None:
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*git, *arguments], cwd=tmp_path, check=True, capture_output=True)

    run("init", "-q", "-b", "main")
    (tmp_path / "tests").mkdir()
    (tmp_path / "tests/core_support.py").write_text("x = 1\n" * 30)
    run("add", "-A")
    run("commit", "-q", "-m", "base")
    run("checkout", "-q", "-b", "topic")
    run("mv", "tests/core_support.py", "tests/core_help.py")
    run("commit", "-q", "-am", "rename")
    previous = os.getcwd()
    os.chdir(tmp_path)
    try:
        assert sorted(changed("main")) == ["tests/core_help.py", "tests/core_support.py"]
    finally:
        os.chdir(previous)
