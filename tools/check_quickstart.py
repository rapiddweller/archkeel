# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Run the README from outside the checkout against the public main wheels."""

import json
import os
import re
import shlex
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import urlopen

README = Path(__file__).resolve().parents[1] / "README.md"


def discovery(command: str, root: Path) -> None:
    args = [*shlex.split(command), "--no-open", "--json"]
    with subprocess.Popen(
        args, cwd=root, stdout=subprocess.PIPE, text=True, start_new_session=True
    ) as studio:
        try:
            assert studio.stdout is not None
            info = json.loads(studio.stdout.readline())
            assert Path(info["root"]).samefile(root) and not info["reused"], info
            # Studio can announce the local URL before the first snapshot is ready.
            deadline = time.monotonic() + 60
            while True:
                try:
                    with urlopen(info["url"] + "api/v1/overview", timeout=10) as response:
                        overview = json.load(response)
                    break
                except HTTPError as exc:
                    if exc.code != 503 or time.monotonic() >= deadline:
                        raise
                    time.sleep(0.25)
            coverage = overview["coverage"]
            assert overview["artifact"]["kind"] == "discovery", overview.keys()
            assert coverage["verdict"] is None and coverage["observed_only"]
            assert any(p["files_indexed"] > 0 for p in coverage["parts"])
        finally:
            if studio.poll() is None:
                studio.terminate()
                try:
                    studio.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    os.killpg(studio.pid, signal.SIGKILL)
                    raise


def check(work: Path, version: str) -> None:
    guide = README.read_text().split("## Install\n", 1)[1].split("### Check your own", 1)[0]
    studio, install, example = re.findall(r"^```sh\n(.*?)\n```$", guide, re.M | re.S)
    clone, cd, checkout, *steps = example.splitlines()
    tools = work / "bin"
    constraints = work / "constraints.txt"
    constraints.write_text(f"archkeel=={version}\n")
    os.environ.update(
        UV_CONSTRAINT=str(constraints),
        UV_TOOL_DIR=str(work / "tools"),
        UV_TOOL_BIN_DIR=str(tools),
        UV_CACHE_DIR=str(work / "cache"),
        PATH=f"{tools}{os.pathsep}{os.environ['PATH']}",
        ARCHKEEL_ALLOW_BUILD="0",
    )
    os.environ.pop("PYTHONPATH", None)
    subprocess.run(shlex.split(clone), cwd=work, check=True)
    assert cd == "cd httpx"
    root = work / "httpx"
    subprocess.run(shlex.split(checkout), cwd=root, check=True)
    discovery(studio, root)
    assert not subprocess.check_output(["git", "status", "--porcelain"], cwd=root)
    setup, identify = install.splitlines()
    subprocess.run(shlex.split(setup), cwd=work, check=True)
    actual = subprocess.check_output(shlex.split(identify), cwd=work, text=True).strip()
    print(actual, flush=True)
    assert actual == f"archkeel {version}", (actual, version)
    # Run every line, including any edits inserted between init and validate.
    result = subprocess.run(
        ["bash", "-eu", "-c", "\n".join(steps)], cwd=root, text=True, stdout=subprocess.PIPE
    )
    print(result.stdout)
    assert result.returncode == 3, result.returncode
    assert (root / ".archkeel.json").is_file()
    config = tomllib.loads((root / "archkeel.toml").read_text())
    assert config["scan"]["python"] == "3.11", config
    assert "validate: UNKNOWN -> exit 3" in result.stdout
    assert "Findings (proven violations): 0 " in result.stdout


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(Path(directory).resolve(), sys.argv[1])
