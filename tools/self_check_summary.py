# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The 40-line text of `make self-check` for an agent that changes ArchKeel (AD-1088).

Run: `python tools/self_check_summary.py --status CODE --log LOG [--result FILE | --dir D]`.
`make self-check` calls it after the gate. It reads the frame from that run.
Each group ends with one `next:` line (AD-1260).
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path
from typing import Any

from file_size import render_selection_comparison, sizes
from self_check_gate import EXIT_OF, one

from archkeel.delivery.words import plain
from archkeel.exchange.core_frame import Status
from archkeel.explorer.query.selection_comparison import compare_selection_sizes

MAX_LINES = 40
LISTED = 5
# A frame lists its rules as [kind, status]. This kind is the only rule kind that finds cycles.
CYCLE_KIND = "no_component_cycles"
# The one result: the frame of the system run, which holds the parts (AD-1380).
RESULT = Path("validation-system/result.json")


def read(path: Path) -> dict[str, Any]:
    document = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(document, dict):
        raise ValueError(f"{path} is not a result object")
    return document


def verdict(document: dict[str, Any] | None) -> str:
    """The status of the system and of each part, or why there is no result."""
    if document is None:
        return "system has no result"
    if refusal := document.get("refusal"):
        return f"system REFUSED ({one(refusal.get('kind'))})"
    status = str(document.get("status"))
    parts = ((document.get("system") or {}).get("parts")) or []
    each = "".join(f" | {part['id']} {part['status']}" for part in parts)
    return f"system {status} (exit {EXIT_OF.get(status, '?')}){each}"


def where(frame: dict[str, Any], evidence: list[str], fallback: str = "?") -> str:
    place = (frame.get("locations") or {}).get(evidence[0]) if evidence else None
    return f"{place['path']}:{place['line']}" if place else fallback


def violations(frames: dict[str, dict[str, Any]]) -> tuple[list[str], int]:
    rows = [
        f"{rule}: {one(row['source'])} -> {one(row['target'])} ({where(frame, row['evidence'])})"
        for frame in frames.values()
        for rule, found in (frame.get("details") or {}).items()
        for row in found
    ]
    lines = [f"violations: {len(rows)}"] + [f"  {row}" for row in rows[:4]]
    if len(rows) > 4:
        lines.append(f"  and {len(rows) - 4} more")
    return lines, len(rows)


def unknown_causes(frames: dict[str, dict[str, Any]]) -> list[str]:
    """The causes of the collection gaps, the largest first: what keeps rules at UNKNOWN."""
    causes: dict[str, list[str]] = {}
    waiting = 0
    for frame in frames.values():
        waiting += len(frame.get("explained") or {})
        for gap in frame.get("collection_gaps") or ():
            cause = plain(gap["reason"]).split(": ", 1)[0]
            subject = next(iter(gap["subjects"]), "no subject")
            causes.setdefault(cause, []).append(where(frame, gap["evidence"], subject))
    ranked = sorted(causes.items(), key=lambda item: (-len(item[1]), item[0]))
    total = sum(len(places) for places in causes.values())
    lines = [
        f"unknown causes (measured, gaps per cause; top {min(LISTED, len(ranked))} of "
        f"{len(ranked)} causes, {total} gaps; {waiting} rules wait):"
    ]
    lines += [
        f"  {len(places)} x {one(cause)} (first: {places[0]})" for cause, places in ranked[:LISTED]
    ]
    lines.append(
        "  next: open the first place of the top cause."
        if ranked
        else "  next: none, no gap in the scan."
    )
    return lines


def written_sites(frames: dict[str, dict[str, Any]]) -> list[str]:
    """The distinct unresolved Rust written sites by cause, whatever the verdict (AD-2260).

    A site uses its ID when it has no span of its own. Each blocker row lists every rule that
    reads the site in `rules`.
    """
    sites: dict[tuple[tuple[str, ...], str], set[str]] = {}
    for frame in frames.values():
        for row in (frame.get("explain") or {}).get("blockers") or ():
            if row.get("kind") != "written_site":
                continue
            if cause := row.get("written_cause"):
                identity = (
                    (row["id"],)
                    if row.get("id")
                    else tuple(
                        sorted(
                            row.get("evidence")
                            or [f"{row.get('source', '')}:{row.get('name', '')}"]
                        )
                    )
                )
                key = (identity, cause)
                sites.setdefault(key, set()).update(row.get("rules") or ())
    causes = Counter(cause for _, cause in sites)
    distinct = {identity for identity, _ in sites}
    rows = sum(len(rules) for rules in sites.values())
    by_cause = ", ".join(f"{name} {count}" for name, count in sorted(causes.items())) or "none"
    return [
        f"unresolved written sites (measured, {len(distinct)} distinct): "
        f"{by_cause} ({rows} rule rows)"
    ]


def top(counter: Counter[str]) -> str:
    return ", ".join(f"{name} {count}" for name, count in counter.most_common(LISTED)) or "none"


def hotspots(frames: dict[str, dict[str, Any]]) -> list[str]:
    """The modules with the most importers and the most imports, over the topology edges."""
    lines = ["hotspots (measured, scanned modules, import edges only):"]
    for name, frame in frames.items():
        topology = frame.get("topology")
        if not topology:
            continue
        scanned = {module["name"] for module in topology["modules"]}
        fan_in: Counter[str] = Counter()
        fan_out: Counter[str] = Counter()
        for edge in topology["edges"]:
            if (
                edge["source"] in scanned
                and edge["target"] in scanned
                and edge["source"] != edge["target"]
            ):
                fan_out[edge["source"]] += 1
                fan_in[edge["target"]] += 1
        partial = len(topology["edges"]) < topology["total"]["edges"]
        lines.append(f"  {name} fan-in: {top(fan_in)}{' (partial)' if partial else ''}")
        lines.append(f"  {name} fan-out: {top(fan_out)}")
    lines.append(
        "  next: a top module touches many others; look at it before you add an import to it."
    )
    return lines


def cycles(frames: dict[str, dict[str, Any]]) -> list[str]:
    found: list[str] = []
    waiting: list[str] = []
    decided = 0
    for name, frame in frames.items():
        for rule, (kind, status) in (frame.get("rules") or {}).items():
            if kind == CYCLE_KIND:
                decided += status != Status.UNKNOWN
                if status == Status.UNKNOWN:
                    waiting.append(rule)
        for rule, listed in (frame.get("explain", {}).get("cycles") or {}).items():
            found += [f"{name} {rule}: {len(item['members'])} members" for item in listed["items"]]
    lines = [
        f"cycles (verdict of {CYCLE_KIND}): {len(found)} found; {decided} rules decide"
        f"; {len(waiting)} wait"
    ]
    lines += [f"  cycle: {row}" for row in found[:3]]
    lines.append(
        "  next: break each cycle at its weakest import."
        if found
        else f"  next: none; {', '.join(waiting[:2])} still waits."
        if waiting
        else "  next: none."
    )
    return lines


def read_git_numstat(repo: Path, base_sha: str, head_sha: str) -> str | None:
    """Read `git diff -M --numstat -z` at the CLI boundary so `shell-query` stays process-free."""
    try:
        done = subprocess.run(
            ["git", "-C", str(repo), "diff", "-M", "--numstat", "-z", f"{base_sha}..{head_sha}"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
    except OSError:
        return None
    return done.stdout if done.returncode == 0 else None


def read_contract_selectors(repo: Path, rev: str) -> dict[str, dict[str, Any]] | None:
    """Read `unit: selection` / `limit` definitions from `.archkeel.json` at `rev`."""
    try:
        done = subprocess.run(
            ["git", "-C", str(repo), "show", f"{rev}:.archkeel.json"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
        if done.returncode != 0:
            return None
        contract = json.loads(done.stdout)
    except (OSError, ValueError):
        return None
    rules = contract.get("rules")
    if not isinstance(rules, list):
        return None
    return {
        str(rule["id"]): rule
        for rule in rules
        if isinstance(rule, dict) and rule.get("kind") == "limit" and "id" in rule
    }


def summary(
    path: Path,
    status: int,
    log: str,
    *,
    base_result: Path | None = None,
    base_sha: str | None = None,
    head_sha: str | None = None,
    repo: Path | None = None,
) -> list[str]:
    try:
        result: dict[str, Any] | None = read(path)
    except (OSError, ValueError):
        result = None
    footer = f"self-check gate exit {status}; full output: {log}"
    if not result or result.get("refusal") or not result.get("rules"):
        try:
            with Path(log).open(encoding="utf-8", errors="replace") as stream:
                failures = (line.strip()[:500] for line in stream if line.startswith("FAIL "))
                reason = next(failures, "")
        except OSError:
            reason = ""
        return [
            "self-check: " + verdict(result if result and result.get("refusal") else None),
            "  measurements unavailable",
            *([f"  {reason}"] if reason else []),
            "  next: inspect the gate log and restore the system result.",
            footer,
        ]
    frames = {"system": result}
    violation_lines, found = violations(frames)
    lines = ["self-check: " + verdict(result)]
    lines += violation_lines
    lines.append("  next: fix each violation." if found else "  next: none.")
    lines += unknown_causes(frames)
    lines += written_sites(frames)
    lines += sizes(
        result.get("file_sizes", {}), result.get("details", {}), result.get("violations", {})
    )
    tail = hotspots(frames) + cycles(frames) + [footer]
    if base_result is not None:
        try:
            base_doc = read(base_result)
        except (OSError, ValueError):
            base_sizes = None
        else:
            base_sizes = (base_doc.get("frame") or base_doc).get("file_sizes", {})
        git_numstat = None
        git_unavailable = False
        base_selectors: dict[str, dict[str, Any]] | None = None
        head_selectors: dict[str, dict[str, Any]] | None = None
        if repo is not None and base_sha and head_sha:
            git_numstat = read_git_numstat(repo, base_sha, head_sha)
            git_unavailable = git_numstat is None
            base_selectors = read_contract_selectors(repo, base_sha) or {}
            head_selectors = read_contract_selectors(repo, head_sha) or {}
        comparison = compare_selection_sizes(
            result.get("file_sizes", {}),
            base_sizes,
            head_sha=head_sha,
            base_sha=base_sha,
            head_selectors=head_selectors,
            base_selectors=base_selectors,
            git_numstat=git_numstat,
            git_numstat_unavailable=git_unavailable,
        )
        budget = max(0, MAX_LINES - len(lines) - len(tail))
        lines += render_selection_comparison(dict(comparison), max_lines=budget)
    if len(lines) + len(tail) > MAX_LINES:
        keep = max(0, MAX_LINES - len(tail) - 1)
        omitted = len(lines) - keep
        lines = lines[:keep] + [f"  ... {omitted} lines omitted (see full output)"]
    lines += tail
    return lines


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--status", type=int, required=True)
    parser.add_argument("--log", required=True)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--dir", type=Path, default=Path("test-artifacts"))
    source.add_argument("--result", type=Path)
    parser.add_argument("--base-result", type=Path)
    parser.add_argument("--base-sha")
    parser.add_argument("--head-sha")
    parser.add_argument("--repo", type=Path)
    given = parser.parse_args(argv)
    print(
        "\n".join(
            summary(
                given.result or given.dir / RESULT,
                given.status,
                given.log,
                base_result=given.base_result,
                base_sha=given.base_sha,
                head_sha=given.head_sha,
                repo=given.repo,
            )
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
