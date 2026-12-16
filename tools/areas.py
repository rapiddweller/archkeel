# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test areas. Each CI test job runs one area."""

import json
import subprocess
from fnmatch import fnmatchcase
from pathlib import Path

# The first area with a matching pattern owns a file, so a specific name comes before its prefix.
# A PR job must take at most about 7 minutes on the slowest runner (AD-341). The same tests took
# up to 2 times as long on one runner as on another, so the summed test time of an area on such a
# runner must stay below about 24 minutes for 4 workers.
AREAS: dict[str, tuple[str, ...]] = {
    "core scans": (
        "test_cli_native_core_scan*.py",
        "test_discovery_projects.py",
        "test_native_core.py",
        "test_part_*.py",
        "test_snapshot_*.py",
        "test_topology_target_holds.py",
        "test_native_self_*.py",
    ),
    "CLI Rust": ("test_cli_native_rust*.py",),
    "CLI, core and explorer": (
        "test_e2e_v6_*.py",
        "test_cli*.py",
        "test_mcp_*.py",
        "test_collector_false_pass_rust_bin_reach.py",  # Needs the compiler type-reach components.
        "test_collector_false_pass_rust_c_void.py",  # Needs rustc-dev.
        "test_collector_false_pass_rust_debug_formatting.py",  # Needs rustc-dev.
        "test_collector_false_pass_rust_macro_call_receipts.py",  # Needs rustc-dev.
        "test_collector_false_pass_rust_registration_scope.py",  # Needs rustc-dev.
        "test_collector_false_pass_rust_window_effect.py",  # Needs rustc-dev.
        "test_core_guide.py",
        "test_core_schema*.py",
        "test_explorer_*.py",
        "test_fingerprint_*.py",
        "test_impact_*.py",
        "test_init_*.py",  # `archkeel init` from the layout and from a snapshot (AD-3422).
        "test_proposals_*.py",  # The operation `proposals` of the Shared Query (AD-3424).
        "test_studio_*.py",  # The Studio contract, vocabulary and TypeScript tests.
        "test_design_inspector.py",
        "test_engineering_zero_hits.py",  # Scans a project with the release core, through the CLI.
        "test_scoped_file_limits.py",  # The same: file limits observed through the CLI.
        "test_live_schemas_ship.py",  # The schemas that the wheel ships.
        "test_native_interface_boundary.py",
        "test_project_demo_snapshots.py",
    ),
    # #2148: the impl oracle (20 summed minutes) has its own job. The PR tier needs one light test
    # in each area, so the three tests of `first_difference` come with it.
    "native impl oracle": (
        "test_collector_native_rust_impl_oracle.py",
        "test_collector_native_python_first_difference.py",
    ),
    "native collector evidence": (
        "test_collector_native_catalog.py",
        "test_collector_native_rust*.py",
        "test_collector_native_scaling_sites.py",
    ),
    "native collectors": ("test_collector_native_*.py",),
    "collectors": (
        "test_dart_grammar_parity.py",
        "test_typescript_*.py",
        "test_collector_*.py",
        "test_parallel_execution.py",
    ),
    # The verification result: Studio, the shared query and the summary (the check name stays).
    "reports": (
        "test_explorer_verification*.py",
        "test_verification_finding_source_browser.py",
        "test_cli_verdict_view.py",
        "test_studio_design_ts.py",
    ),
    "self-check and CI": (
        "test_area_selection.py",
        "test_native_touched.py",
        "test_pr_report.py",
        "test_timeout_support.py",
        "test_core_cache.py",
        "test_decision_index.py",
        "test_fetch_history.py",
        "test_make_gate.py",
        "test_oracle_guard.py",
        "test_main_build.py",
        "test_make_self_check.py",
        "test_make_self_scan_cache.py",
        "test_self_scan_cache.py",
        "test_self_check_gate.py",
        "test_self_check_summary.py",
        "test_ci_budget.py",
        "test_ci_failure_summary.py",
        "test_phase_timings.py",
        "test_ci_daily.py",
        "test_native_ci.py",
        "test_native_report.py",
        "test_native_standard_library.py",
        "test_native_versions.py",
        "test_scan_premise_without_frame.py",
        "test_facts_schema_history.py",
        "test_rust_*.py",
        "test_browser_*.py",
        "test_publish_release.py",
        "test_system_parts.py",
        "test_pypi_description.py",
        "test_shipped_skills.py",
        "test_skill.py",
        "test_story_install.py",
    ),
}


# These tests also match the wide patterns of the CLI area: the area named here owns them.
_OWNS_FIRST = ("reports",)


def area_of(file_name: str) -> str | None:
    ordered = [*_OWNS_FIRST, *(area for area in AREAS if area not in _OWNS_FIRST)]
    return next(
        (area for area in ordered for p in AREAS[area] if fnmatchcase(file_name, p)),
        None,
    )


# AD-674: the nightly tier. These files hold the scaling, memory and large-scan tests: the nine
# files that made 73 % of the summed test time (PIPELINE-TEST-AUDIT.md). The PR and main tiers run
# `-m "not slow"`; the nightly Full run (`make full-test`) runs every test.
SLOW_FILES = frozenset(
    {
        "test_collector_native_scaling.py",
        "test_collector_native_scaling_sites.py",
        "test_collector_native_rust_scaling.py",
        "test_cli_native_core_scan_large.py",
        "test_cli_native_core_scan_rust.py",
        "test_cli_phase_timings_reference.py",
        "test_collector_native_rust_impl_oracle.py",
    }
)

# AD-674: files that a PR gate of 3 minutes cannot afford. Each took 8 s or more of summed
# test time in the full run of 2026-11-16, or builds a workspace copy. The main tier runs them;
# the PR tier does not.
HEAVY_FILES = frozenset(
    {
        "test_cli_core_contract_hygiene.py",
        "test_cli_core_inside_trees.py",
        "test_cli_core_ts_config_dropped.py",
        "test_cli_installed_wheel.py",
        "test_cli_native_core_scan_work.py",
        "test_cli_native_dart_imports.py",
        "test_cli_native_global_code.py",
        "test_cli_native_global_forms.py",
        "test_cli_native_global_writes.py",
        "test_cli_native_python_import_gaps.py",
        "test_cli_native_python_imports.py",
        "test_cli_native_python_indirect.py",
        "test_cli_native_python_reexport.py",
        "test_cli_native_rust_resolved_call.py",
        "test_cli_native_rust_resolved_call_closed.py",
        "test_cli_native_rust_resolved_call_globals.py",
        "test_cli_native_rust_selected_eq_edge.py",
        "test_cli_native_rust_type_port.py",
        "test_cli_native_ts_reference_types.py",
        "test_cli_native_type_publication.py",
        "test_cli_python_interface.py",
        "test_cli_python_profile_limits.py",
        "test_cli_python_review_plants.py",
        "test_cli_python_sites.py",
        "test_cli_python_symbols.py",
        "test_cli_python_syspath.py",
        "test_cli_report_output.py",
        "test_cli_report_topology.py",
        # The main tier builds the core and fills the registry for the offline Serde witness.
        "test_collector_false_pass_rust_serde_dispatch.py",
        "test_collector_native_digest.py",
        "test_collector_native_records.py",
        "test_collector_native_rust_definitions_oracle.py",
        "test_collector_native_rust_impl_oracle.py",
        "test_collector_native_rust_module_oracle.py",
        "test_collector_native_rust_oracle.py",
        "test_collector_native_rust_unextracted.py",
        "test_native_report.py",
        "test_parallel_execution.py",
    }
)

# AD-674: the PR tier runs the fast tests of the areas that a change can reach. The first matching
# pattern wins; a changed path that matches no pattern selects every area, so a new directory can
# never run no test. Every Python file change selects every area.
ALL = "all"
TOUCHES: tuple[tuple[str, tuple[str, ...] | str], ...] = (
    ("tests/test_*.py", ()),
    (
        "src/studio/*",
        ("core scans", "CLI Rust", "CLI, core and explorer", "reports", "self-check and CI"),
    ),
    ("src/archkeel/cli/*", ALL),
    ("src/*", ("core scans", "CLI Rust", "CLI, core and explorer", "self-check and CI")),
    ("schema/*", ("core scans", "CLI Rust", "CLI, core and explorer", "self-check and CI")),
    ("fixtures/*", ("core scans", "CLI Rust", "CLI, core and explorer", "collectors")),
    # AD-736: a shared helper of the tests and the area table can change any area.
    ("tests/conftest.py", ALL),
    ("tests/areas.py", ALL),
    ("tools/areas.py", ALL),
    ("tools/select_areas.py", ALL),
    ("tools/rustc-facts/*", ALL),
    ("tools/*", ("self-check and CI", "reports")),
    (".github/workflows/area-checks.yml", ALL),
    (".github/workflows/ci.yml", ALL),
    (".github/workflows/pr-gate.yml", ALL),
    ("tests/*_support.py", ALL),
    ("tests/*_plants.py", ALL),
    ("tests/*", ("self-check and CI",)),
    (".github/*", ("self-check and CI",)),
    ("docs/*", ("self-check and CI",)),
    ("skills/*", ("self-check and CI",)),
    ("Makefile", ALL),
    ("pyproject.toml", ALL),
    ("uv.lock", ALL),
)

# The fast gate excludes slow and native_wheel tests. Cargo tracks the linked collectors.
# None marks a direct read of the whole workspace.
CORE = frozenset({"archkeel-core"})
NATIVE_OBSERVERS: dict[str, frozenset[str] | None] = {
    "core scans": CORE,
    "CLI Rust": CORE,
    "CLI, core and explorer": CORE,
    "native impl oracle": frozenset(),  # The fast area runs only the text-difference tests.
    "native collector evidence": None,  # The Rust oracle scans src/engine/ itself.
    "native collectors": None,  # The build-digest tests read the whole native tree.
    "collectors": CORE,
    "reports": CORE | {"archkeel-report"},  # The Rust crate publishes the verification result.
    "self-check and CI": CORE
    | {
        "archkeel-build-support",
        "archkeel-facts",
        "archkeel-model",
        "archkeel-eval",
        "archkeel-report",
    },
}
ROOT = Path(__file__).resolve().parents[1]


def is_slow(file_name: str) -> bool:
    return file_name in SLOW_FILES


def is_heavy(file_name: str) -> bool:
    return file_name in HEAVY_FILES


def _native_areas(paths: list[str], root: Path) -> set[str]:
    # A manifest edit can remove an edge from the current graph.
    if any(Path(path).name == "Cargo.toml" for path in paths):
        return set(AREAS)
    if NATIVE_OBSERVERS.keys() != AREAS.keys():
        return set(AREAS)
    try:
        root = root.resolve()
        # Select before installing the pinned compiler. Use the runner's default Cargo.
        metadata = json.loads(
            subprocess.run(
                [
                    "cargo",
                    "metadata",
                    "--offline",
                    "--locked",
                    "--no-deps",
                    "--format-version",
                    "1",
                    "--manifest-path",
                    "src/engine/Cargo.toml",
                ],
                cwd=root,
                capture_output=True,
                check=True,
                timeout=10,
            ).stdout
        )
        packages = metadata["packages"]
        if {package["id"] for package in packages} != set(metadata["workspace_members"]):
            return set(AREAS)
        directories = {
            Path(package["manifest_path"]).parent.relative_to(root).as_posix(): package["name"]
            for package in packages
        }
        impacted: set[str] = set()
        for path in paths:
            owners = [
                name for directory, name in directories.items() if path.startswith(directory + "/")
            ]
            if len(owners) != 1:
                return set(AREAS)
            impacted.add(owners[0])

        crates = set(directories.values())
        users: dict[str, set[str]] = {crate: set() for crate in crates}
        for package in packages:
            for dependency in package["dependencies"]:
                if "path" in dependency:
                    directory = Path(dependency["path"]).relative_to(root).as_posix()
                    users[directories[directory]].add(package["name"])
                elif dependency["name"] in crates:
                    users[dependency["name"]].add(package["name"])
    except (OSError, subprocess.SubprocessError, KeyError, TypeError, ValueError):
        return set(AREAS)

    pending = list(impacted)
    while pending:
        more = users[pending.pop()] - impacted
        impacted.update(more)
        pending.extend(more)
    if any(
        observed is not None and not observed <= crates for observed in NATIVE_OBSERVERS.values()
    ):
        return set(AREAS)
    return {
        area
        for area, observed in NATIVE_OBSERVERS.items()
        if observed is None or observed & impacted
    }


def areas_of_change(paths: list[str], *, root: Path = ROOT) -> list[str]:
    """The areas that the changed paths select, in the order of AREAS (AD-674)."""
    chosen: set[str] = set()
    native = []
    for path in paths:
        if path.startswith("src/engine/"):
            native.append(path)
            continue
        if path.endswith(".py"):
            return list(AREAS)
        rule = next((areas for pattern, areas in TOUCHES if fnmatchcase(path, pattern)), ALL)
        if rule == ALL:
            return list(AREAS)
        chosen.update(rule)
    if native:
        chosen.update(_native_areas(native, root))
    return [area for area in AREAS if area in chosen]


GATE_FILES = frozenset(
    {
        "Makefile",
        "tests/areas.py",
        "tools/areas.py",
        "tools/select_areas.py",
        ".github/workflows/area-checks.yml",
        ".github/workflows/ci.yml",
        ".github/workflows/pr-gate.yml",
    }
)


def rust_checks(paths: list[str]) -> bool:
    return any(
        path.startswith(("src/engine/", "tools/rustc-facts/")) or path in GATE_FILES
        for path in paths
    )


# AD-1062: a change to these paths can change the result of a real project, so the PR gate fetches
# the pinned sources of the real-project fixtures (`fixtures/matrix.json`). Native Python and Dart
# collectors live under `src/engine/`; no Python collector remains.
FETCH_FILES = frozenset(
    {
        "tools/fixture_source.py",
        "tools/fixture_tree.py",
        "tests/test_cli_fixture_matrix.py",
        ".github/workflows/area-checks.yml",
    }
)


def fetch_sources(paths: list[str]) -> bool:
    return any(
        path.startswith(("src/engine/", "fixtures/", "tools/rustc-facts/")) or path in FETCH_FILES
        for path in paths
    )


def parallel_areas(paths: list[str]) -> list[str]:
    return areas_of_change(paths) or ["self-check and CI"]
