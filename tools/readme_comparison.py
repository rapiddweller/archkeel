# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Refresh the README comparison from the installed-wheel measurements."""

import json
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]


def comparison() -> str:
    data = json.loads((ROOT / "docs/comparison.json").read_text())["performance_update"]
    projects = data["projects"]
    verification = data["verification_benchmark"]["projects"]
    lines = [
        "## Comparison",
        "<!-- Refresh with python3 tools/readme_comparison.py -->",
        "",
        f"Installed wheel `{data['candidate'][:9]}` on {data['host']}, {data['date']}. "
        "Medians of five runs. Each cold start used an empty store.",
        "The clock starts when the process starts. It excludes installation and builds.",
        "",
        "| Verification and navigation | Validate | Base ready | First code search "
        "| Restart to first answer | Warm findings | Warm code search | Base / total |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for key, name in (("archkeel", "ArchKeel"), ("httpx", "HTTPX")):
        extra = verification[key]["candidate"]
        # The main HTTPX comparison uses code-only mode, which has no verification contract.
        run = extra if key == "httpx" else projects[key]["candidate"]
        cold = run["cold"]
        lines.append(
            f"| {name} `{projects[key]['commit'][:9]}` | {median(extra['validate_seconds']):.2f} s "
            f"| {cold['ready_seconds']:.2f} s | {cold['first_answer_seconds']:.2f} s "
            f"| {run['restart']['first_answer_seconds']:.2f} s "
            f"| {median(extra['warm_findings_seconds']) * 1000:.1f} ms "
            f"| {cold['warm_query_seconds'] * 1000:.1f} ms "
            f"| {cold['base_bytes'] / 1e6:.2f} / {cold['store_bytes'] / 1e6:.2f} MB |"
        )
    lines += [
        "",
        "Validation ran separately with project builds disabled. The two test revisions returned",
        f"{verification['archkeel']['candidate']['verdict']} for ArchKeel and "
        f"{verification['httpx']['candidate']['verdict']} for the HTTPX draft.",
        "The HTTPX code-only run in the full comparison starts without the draft.",
        "Total includes all Explorer stores after the first search. Restart reuses them.",
        "",
        "We checked known callers of one function in each of seven projects. The timing columns",
        "below use `locate_core` in ArchKeel. The tools index different scopes.",
        "",
        "| MCP server | Callers found in the sample | First answer | Restart | Warm search |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for tool, name in (
        ("candidate", "ArchKeel"),
        ("serena", f"[Serena](https://github.com/oraios/serena) {data['serena']}"),
        (
            "cbm",
            f"[Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp) {data['cbm']}",
        ),
    ):
        samples = [project[tool]["sample"] for project in projects.values()]
        # CBM returns caller names. The other tools also return individual call sites.
        prefix = "" if tool == "cbm" else "caller_"
        found = sum(row[prefix + "found"] for row in samples)
        reference = sum(row[prefix + "reference"] for row in samples)
        run = projects["archkeel"][tool]
        lines.append(
            f"| {name} | {found}/{reference} | {run['cold']['first_answer_seconds']:.2f} s "
            f"| {run['restart']['first_answer_seconds']:.2f} s "
            f"| {run['cold']['warm_query_seconds'] * 1000:.1f} ms |"
        )
    lines += [
        "",
        "The sample measures caller recall for seven functions. Project-wide coverage is unknown.",
        "ArchKeel also checks contract rules and reports UNKNOWN when evidence is missing.",
        "See the [seven projects and method](docs/comparison.md) and "
        "[commands and data](docs/comparison.json).",
    ]
    return "\n".join(lines)


if __name__ == "__main__":
    path = ROOT / "README.md"
    text = path.read_text()
    start = text.index("## Comparison\n")
    end = text.index("## How ArchKeel verifies architecture\n", start)
    path.write_text(text[:start] + comparison() + "\n\n" + text[end:])
