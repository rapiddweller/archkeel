# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Collect failed jobs, steps and test names from this Actions run."""

import json
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

NO_STEP = ": no step ran, because no runner took the job or the run stopped first; no check failed"


def report(jobs: list[dict], directory: Path) -> str:
    lines = ["## Verification failures", ""]
    for job in jobs:
        failed_steps = [
            step
            for step in job.get("steps", [])
            if step["conclusion"] in ("failure", "cancelled", "timed_out")
        ]
        if job["conclusion"] in ("failure", "cancelled", "timed_out", "action_required"):
            # #3024: a job without a step had no runner or was stopped first, so no check ran in it.
            cause = "" if job.get("steps") else NO_STEP
            lines.append(f"- Job `{job['name']}`: {job['conclusion']}{cause}")
        elif failed_steps:
            lines.append(f"- Job `{job['name']}`: {job['conclusion']} (non-blocking)")
        else:
            continue
        for step in failed_steps:
            lines.append(f"  - Step `{step['name']}`: {step['conclusion']}")
    for path in sorted(directory.rglob("*.xml")):
        try:
            root = ET.parse(path).getroot()
        except ET.ParseError as error:
            lines.append(f"- Invalid JUnit `{path.name}`: {error}")
            continue
        for case in root.iter("testcase"):
            if case.find("failure") is not None or case.find("error") is not None:
                lines.append(f"- Test `{case.get('classname', '')}::{case.get('name', '')}`")
    for path in sorted(directory.rglob("*.log")):
        for line in path.read_text(errors="replace").splitlines():
            if re.match(r"^test .+ \.\.\. FAILED$", line) or line.startswith("FAILED "):
                lines.append(f"- Test `{line}`")
            elif re.match(r"^make(?:\[\d+\])?: \*\*\* \[.+\]", line):
                lines.append(f"- Check `{line}`")
    if len(lines) == 2:
        lines.append("No failures reported.")
    return "\n".join(lines)


def main() -> int:
    run = os.environ["GITHUB_RUN_ID"]
    repo = os.environ["GITHUB_REPOSITORY"]
    attempt = os.environ["GITHUB_RUN_ATTEMPT"]
    command = [
        "gh",
        "api",
        "--paginate",
        "--slurp",
        f"repos/{repo}/actions/runs/{run}/attempts/{attempt}/jobs?per_page=100",
    ]
    try:
        pages = json.loads(subprocess.check_output(command, text=True))
        directory = Path(os.environ["RUNNER_TEMP"]) / "verification-artifacts"
        directory.mkdir(parents=True, exist_ok=True)
        subprocess.run(
            ["gh", "run", "download", run, "--repo", repo, "--dir", str(directory)],
            check=True,
        )
        print(report([job for page in pages for job in page["jobs"]], directory))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Could not collect verification failures: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
