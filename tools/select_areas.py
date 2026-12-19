# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Print the test areas or flat CI execution plan that a change selects (AD-674, AD-736).

`python -m tools.select_areas <base-ref>` reads `git diff --name-only --no-renames
<base-ref>...HEAD` (a rename lists the old and the new path), applies `tools/areas.py` and prints
one `--area '<name>'` option for each selected area, ready for pytest.
`python -m tools.select_areas --fetch <base-ref>` prints `fetch` when a change can alter the
result of a real project (`areas.fetch_sources`), else `skip`. A bad ref exits non-zero.
`python -m tools.select_areas --plan <base-ref> --event <event> --draft <true|false>` prints one
flat JSON object derived from `tools.areas.PLAN_RULES` for `check.yml`.
"""

from __future__ import annotations

import json
import shlex
import subprocess
import sys
from pathlib import Path

from tools.areas import (
    ALL,
    AREAS,
    NATIVE,
    PLAN_EVENTS,
    ROOT,
    area_of,
    areas_of_change,
    fetch_sources,
    native_areas,
    parallel_areas,
    rule_for_path,
    rust_checks,
)


def changed(base: str) -> list[str]:
    done = subprocess.run(
        ["git", "diff", "--name-only", "--no-renames", f"{base}...HEAD"],
        capture_output=True,
        text=True,
        check=True,
    )
    return [line for line in done.stdout.splitlines() if line]


def _plan_dict(
    *,
    need_core: bool = False,
    run_base: bool = False,
    run_lint: bool = False,
    run_studio_check: bool = False,
    areas: list[str] | None = None,
    test_files: list[str] | None = None,
    run_rust_checks: bool = False,
    run_rust_compiler_tests: bool = False,
    run_workflow_lint: bool = False,
    run_wheel_e2e: bool = False,
    fetch: bool = False,
    is_draft: bool = False,
) -> dict[str, bool | list[str]]:
    selected_areas = areas or []
    selected_tests = test_files or []
    return {
        "need_core": need_core,
        "run_base": run_base,
        "run_lint": run_lint,
        "run_studio_check": run_studio_check,
        "run_areas": bool(selected_areas),
        "areas": selected_areas,
        "run_changed_tests": bool(selected_tests),
        "test_files": selected_tests,
        "run_rust_checks": run_rust_checks,
        "run_rust_compiler_tests": run_rust_compiler_tests,
        "run_workflow_lint": run_workflow_lint,
        "run_wheel_e2e": run_wheel_e2e,
        "fetch_sources": fetch,
        "run_draft_gate": is_draft,
        "run_pr_gate": not is_draft,
    }


def plan_of_change(
    paths: list[str],
    *,
    event: str = "pull_request",
    draft: bool = False,
    root: Path = ROOT,
) -> dict[str, bool | list[str]]:
    """Compute the flat CI execution plan from `tools.areas.PLAN_RULES`."""
    if event not in PLAN_EVENTS:
        raise ValueError(f"unknown event: {event}")
    is_draft = event == "pull_request" and draft
    if event == "merge_group":
        return _plan_dict(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_studio_check=True,
            areas=list(AREAS),
            run_rust_checks=True,
            run_rust_compiler_tests=True,
            run_workflow_lint=True,
            run_wheel_e2e=True,
            fetch=True,
            is_draft=False,
        )
    matched = [(path, rule_for_path(path)) for path in paths]
    if matched and all(rule.docs_only for _, rule in matched):
        return _plan_dict(is_draft=is_draft)
    chosen_areas: set[str] = set()
    native_paths: list[str] = []
    candidate_tests: list[str] = []
    for path, rule in matched:
        if rule.docs_only:
            continue
        if rule.changed_tests_only:
            if (root / path).is_file():
                candidate_tests.append(path)
            else:
                owner = area_of(Path(path).name)
                chosen_areas.update([owner] if owner is not None else AREAS)
        elif rule.areas == ALL:
            chosen_areas.update(AREAS)
        elif rule.areas == NATIVE:
            native_paths.append(path)
        elif isinstance(rule.areas, tuple):
            chosen_areas.update(rule.areas)
    if native_paths:
        chosen_areas.update(native_areas(native_paths, root))
    ordered_areas = [] if is_draft else [area for area in AREAS if area in chosen_areas]
    selected_tests = (
        []
        if is_draft
        else sorted({p for p in candidate_tests if area_of(Path(p).name) not in chosen_areas})
    )
    return _plan_dict(
        need_core=True,
        run_base=True,
        run_lint=any(rule.lint for _, rule in matched),
        run_studio_check=any(rule.studio_check for _, rule in matched),
        areas=ordered_areas,
        test_files=selected_tests,
        run_rust_checks=any(rule.rust_checks for _, rule in matched),
        run_rust_compiler_tests=(not is_draft)
        and any(rule.rust_compiler_tests for _, rule in matched),
        run_workflow_lint=any(rule.workflow_lint for _, rule in matched),
        run_wheel_e2e=(not is_draft) and any(rule.wheel_e2e for _, rule in matched),
        fetch=(not is_draft) and any(rule.fetch_sources for _, rule in matched),
        is_draft=is_draft,
    )


def _parse_plan_args(argv: list[str]) -> tuple[str, str, bool]:
    if len(argv) != 6 or argv[0] != "--plan" or argv[2] != "--event" or argv[4] != "--draft":
        raise ValueError(
            "usage: select_areas --plan <base> --event <pull_request|merge_group|workflow_dispatch>"
            " --draft <true|false>"
        )
    base, event, draft_raw = argv[1], argv[3], argv[5].lower()
    if event not in PLAN_EVENTS:
        raise ValueError(f"unknown event: {event}")
    if draft_raw not in {"true", "false"}:
        raise ValueError(f"invalid --draft value: {argv[5]}")
    if event != "merge_group" and not base:
        raise ValueError("base ref is required unless --event is merge_group")
    return base, event, draft_raw == "true"


def main(argv: list[str]) -> int:
    if argv[:1] == ["--plan"]:
        base, event, draft = _parse_plan_args(argv)
        paths = [] if event == "merge_group" else changed(base)
        print(json.dumps(plan_of_change(paths, event=event, draft=draft), sort_keys=True))
        return 0
    if len(argv) == 2 and argv[0] == "--fetch":
        print("fetch" if fetch_sources(changed(argv[1])) else "skip")
        return 0
    if len(argv) == 3 and argv[0] == "--job":
        if argv[1] != "native" and argv[1] not in AREAS:
            raise ValueError(f"unknown test area: {argv[1]}")
        paths = changed(argv[2])
        selected = rust_checks(paths) if argv[1] == "native" else argv[1] in parallel_areas(paths)
        print("run" if selected else "no matching paths")
        return 0
    areas = areas_of_change(changed(argv[0])) or ["self-check and CI"]
    print(" ".join(f"--area {shlex.quote(area)}" for area in areas))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
