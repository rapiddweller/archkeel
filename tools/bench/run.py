# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`make bench`: measure the release wheel of one commit through the MCP server, always alike.

The parameters are fixed: four projects at pinned commits, the default start of `archkeel-mcp`,
cold and warm, three runs. The command refuses to start while a build runs or another bench
holds the lock. A build process during a session stops the bench without a result. The result is
one Markdown row for each project and mode; `--publish` appends it to the history issue.
"""

from __future__ import annotations

import argparse
import dataclasses
import fcntl
import json
import os
import platform
import re
import shutil
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path
from typing import NamedTuple

from tools.bench.history import table
from tools.bench.session import Session, builds, processes, run_session

REPOSITORY = "rapiddweller/archkeel"
HISTORY_ISSUE = 3041
RUNS = 3
MODES = ("cold", "warm")
SERVER_PYTHON = "3.13"
REPO_ROOT = Path(__file__).resolve().parents[2]


class Project(NamedTuple):
    name: str
    url: str
    commit: str
    symbol: str


# The ArchKeel project is the clone of the earlier runs (#2632), so the history continues them.
PROJECTS = (
    Project(
        "archkeel",
        "https://github.com/rapiddweller/archkeel",
        "710deddb68501b5e90f0e6bba64dc9cf71d322e9",
        "locate_core",
    ),
    Project(
        "httpx",
        "https://github.com/encode/httpx",
        "e347fb5e93b91f7cf63a575f595f33db8d90fe20",
        "primitive_value_to_str",
    ),
    Project(
        "fd",
        "https://github.com/sharkdp/fd",
        "d5e53849ce96ee1dd8a9a8daa50942bc820d7811",
        "merge_exitcodes",
    ),
    Project(
        "immer",
        "https://github.com/immerjs/immer",
        "f7ed8c8f61d4bff2b91ad4876dcd36b4514ed8bc",
        "getPlugin",
    ),
)


class Refusal(Exception):
    """The bench does not start or stops without a result."""


def git(*args: str, cwd: Path = REPO_ROOT) -> str:
    return subprocess.run(
        ["git", *args], cwd=cwd, capture_output=True, text=True, check=True
    ).stdout.strip()


def refuse_builds() -> None:
    running = builds(processes())
    if running:
        raise Refusal("a build runs: " + "; ".join(c[:120] for c in running))


def wheel_of(cache: Path, commit: str) -> Path:
    full = git("rev-parse", "--verify", f"{commit}^{{commit}}")
    found = sorted((cache / "wheels" / full[:9]).glob("archkeel-*.whl"))
    if len(found) != 1:
        raise Refusal(f"no single wheel of {full[:9]}: run make bench-wheel BENCH_COMMIT={commit}")
    return found[0]


def commit_of(version: str) -> str:
    """The full commit of a version such as `5.0.0.dev122+g97aa405b7`."""
    found = re.search(r"\+g([0-9a-f]{7,40})", version)
    if found is None:
        raise Refusal(f"the version {version} names no commit")
    return git("rev-parse", "--verify", f"{found[1]}^{{commit}}")


def install(cache: Path, wheel: Path) -> tuple[Path, str]:
    """Install the wheel alone into a new environment; return the server and the version."""
    venv = cache / "venvs" / wheel.stem
    shutil.rmtree(venv, ignore_errors=True)
    subprocess.run(["uv", "venv", "-q", "--python", SERVER_PYTHON, str(venv)], check=True)
    # Without compiled bytecode, the first session of the new environment pays the compilation.
    subprocess.run(
        [
            "uv",
            "pip",
            "install",
            "-q",
            "--compile-bytecode",
            f"archkeel[mcp] @ {wheel.resolve().as_uri()}",
        ],
        env={**os.environ, "VIRTUAL_ENV": str(venv)},
        check=True,
    )
    out = subprocess.run(
        [str(venv / "bin" / "archkeel"), "--version"], capture_output=True, text=True, check=True
    )
    return venv / "bin" / "archkeel-mcp", out.stdout.split()[-1]


def checkout(cache: Path, project: Project) -> Path:
    """A clone of the project at its pinned commit. A changed clone is refused, not repaired."""
    root = cache / "projects" / project.name
    if not root.exists():
        subprocess.run(["git", "clone", "-q", "--no-checkout", project.url, str(root)], check=True)
        git("checkout", "-q", "--detach", project.commit, cwd=root)
    if git("rev-parse", "HEAD", cwd=root) != project.commit or git(
        "status", "--porcelain", cwd=root
    ):
        raise Refusal(f"{root} is not a clean clone at {project.commit[:9]}")
    return root


def measure(cache: Path, server: Path, roots: dict[str, Path], results: Path) -> list[Session]:
    sessions = []
    for run in range(1, RUNS + 1):
        for project in PROJECTS:
            state = cache / "state" / project.name
            for mode in MODES:
                refuse_builds()
                record = run_session(
                    server,
                    roots[project.name],
                    state,
                    project.symbol,
                    Session(project.name, mode, run),
                )
                with results.open("a") as out:
                    out.write(json.dumps(dataclasses.asdict(record)) + "\n")
                if record.builds:
                    raise Refusal(
                        f"a build ran during {project.name} {mode} {run}: {record.builds[0]}"
                    )
                checkout(cache, project)
                sessions.append(record)
                print(
                    f"{project.name} {mode} {run}: initialize {record.initialize}, "
                    f"definition {record.definition}, caller {record.caller}, "
                    f"refused {record.refused}",
                    file=sys.stderr,
                    flush=True,
                )
    return sessions


def report(version: str, commit: str, sessions: list[Session]) -> str:
    date = datetime.now(UTC).date().isoformat()
    host = f"{platform.platform()}, {os.cpu_count()} cores"
    return f"{table(date, commit[:9], sessions)}\n\nWheel {version}; host {host}.\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--commit", help="measure the wheel that make bench-wheel built")
    source.add_argument("--wheel", type=Path, help="measure this release wheel")
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--publish", action="store_true", help="append the rows to the issue")
    args = parser.parse_args(argv)
    cache: Path = args.cache.resolve()
    cache.mkdir(parents=True, exist_ok=True)
    with (cache / "bench.lock").open("w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            refuse_builds()
        except BlockingIOError:
            print("refused: another bench runs", file=sys.stderr)
            return 2
        except Refusal as refusal:
            print(f"refused: {refusal}", file=sys.stderr)
            return 2
        try:
            wheel = args.wheel or wheel_of(cache, args.commit)
            server, version = install(cache, wheel)
            commit = commit_of(version)
            if args.commit is not None and commit != git("rev-parse", "--verify", args.commit):
                raise Refusal(f"the wheel {wheel.name} is not of {args.commit}")
            roots = {p.name: checkout(cache, p) for p in PROJECTS}
            stamp = datetime.now(UTC).strftime("%Y%m%dT%H%M%SZ")
            results = cache / "results" / f"{commit[:9]}-{stamp}.jsonl"
            results.parent.mkdir(exist_ok=True)
            sessions = measure(cache, server, roots, results)
        except Refusal as refusal:
            print(f"stopped without a result: {refusal}", file=sys.stderr)
            return 3
    text = report(version, commit, sessions)
    print(text)
    if args.publish:
        subprocess.run(
            [
                "gh",
                "issue",
                "comment",
                str(HISTORY_ISSUE),
                "--repo",
                REPOSITORY,
                "--body-file",
                "-",
            ],
            input=text,
            text=True,
            check=True,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
