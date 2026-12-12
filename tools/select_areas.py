# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Print the test areas that a change selects (AD-674, AD-736).

`python -m tools.select_areas <base-ref>` reads `git diff --name-only --no-renames
<base-ref>...HEAD` (a rename lists the old and the new path), applies `tools/areas.py` and prints
one `--area '<name>'` option for each selected area, ready for pytest.
`python -m tools.select_areas --fetch <base-ref>` prints `fetch` when a change can alter the
result of a real project (`areas.fetch_sources`), else `skip`. A bad ref exits non-zero.
A change without files selects the area `self-check and CI`, so the selection is never empty.
"""

from __future__ import annotations

import shlex
import subprocess
import sys

from tools.areas import AREAS, areas_of_change, fetch_sources, parallel_areas, rust_checks


def changed(base: str) -> list[str]:
    done = subprocess.run(
        ["git", "diff", "--name-only", "--no-renames", f"{base}...HEAD"],
        capture_output=True,
        text=True,
        check=True,
    )
    return [line for line in done.stdout.splitlines() if line]


def main(argv: list[str]) -> int:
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
