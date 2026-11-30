# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind release inputs to one Git repository and validate JSON field types."""

import hashlib
import json
import os
import subprocess
from collections.abc import Mapping
from pathlib import Path

Object = dict[str, object]


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def loads(text: str) -> object:
    def unique(pairs: list[tuple[str, object]]) -> Object:
        result: Object = {}
        for key, value in pairs:
            require(key not in result, f"duplicate JSON key: {key}")
            result[key] = value
        return result

    return json.loads(text, object_pairs_hook=unique)


def digest(payload: object) -> str:
    canonical = json.dumps(payload, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(canonical.encode()).hexdigest()


def obj(value: object) -> Object:
    if not isinstance(value, dict):
        raise ValueError("expected a JSON object")
    return value


def array(value: object) -> list[object]:
    if not isinstance(value, list):
        raise ValueError("expected a JSON array")
    return value


def text(value: object) -> str:
    if not isinstance(value, str) or not value:
        raise ValueError("expected nonempty text")
    return value


def optional_text(value: object) -> str | None:
    return None if value is None else text(value)


def repository_file(root: Path, name: str) -> Path:
    path = Path(name)
    require(not path.is_absolute() and ".." not in path.parts, f"unsafe file: {name}")
    found = (root / path).resolve(strict=True)
    require(found.is_relative_to(root) and found.is_file(), f"unsafe file: {name}")
    return found


def bound_file(root: Path, files: Mapping[str, object], name: str) -> bytes:
    data = committed_file(root, name)
    require(files.get(name) == hashlib.sha256(data).hexdigest(), f"unbound file: {name}")
    return data


def committed_file(root: Path, name: str) -> bytes:
    data = repository_file(root, name).read_bytes()
    require(data == git_bytes(root, "show", f"HEAD:{name}"), f"uncommitted file: {name}")
    return data


def git_bytes(root: Path, *args: str) -> bytes:
    environment = {
        name: os.environ[name]
        for name in ("PATH", "HOME", "SystemRoot", "SYSTEMROOT")
        if name in os.environ
    }
    environment |= {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
    done = subprocess.run(
        [
            "git",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
            "-c",
            f"core.hooksPath={os.devnull}",
            "-C",
            str(root),
            *args,
        ],
        env=environment,
        capture_output=True,
        timeout=60,
    )
    if done.returncode:
        raise ValueError(f"Git could not verify {' '.join(args[:2])} in {root}")
    return done.stdout


def git(root: Path, *args: str) -> str:
    return git_bytes(root, *args).decode().strip()


def revision(root: Path) -> tuple[str, Path]:
    require(Path(git(root, "rev-parse", "--show-toplevel")).resolve() == root, "wrong root")
    repository = Path(git(root, "rev-parse", "--path-format=absolute", "--git-common-dir"))
    require(not (repository / "info" / "grafts").exists(), "repository uses Git grafts")
    require(not git(root, "status", "--porcelain", "--untracked-files=normal"), "dirty checkout")
    return git(root, "rev-parse", "HEAD"), repository.resolve()
