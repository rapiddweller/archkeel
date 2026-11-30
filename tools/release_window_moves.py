# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Prove window moves from typed compiler evidence and unchanged Git source."""

import hashlib
from collections import Counter, defaultdict
from collections.abc import Collection
from dataclasses import dataclass
from functools import cache
from pathlib import Path

from tools.release_inputs import Object, array, git_bytes, obj, text

WindowKey = tuple[str, str]


@dataclass(frozen=True)
class Dispatch:
    caller: str
    target: str
    cause: str
    configuration: str


@dataclass(frozen=True)
class Site:
    path: str
    line: int | None


@dataclass(frozen=True)
class MoveEvidence:
    before: Dispatch
    after: Dispatch
    caller_before: Site
    caller_after: Site
    target_before: Site
    target_after: Site


@dataclass(frozen=True)
class Witness:
    dispatch: Dispatch
    caller: Site
    target: Site


def _site(raw: object) -> Site:
    site = obj(raw)
    line = site.get("line")
    if line is not None and (type(line) is not int or line < 1):
        raise ValueError("invalid dispatch line")
    return Site(text(site["file"]), line)


@cache
def _source(root: Path, revision: str, path: str) -> bytes:
    # Read the committed blob. A worktree may have filters or generated source.
    return git_bytes(root, "show", f"{revision}:{path}")


def _anchor(root: Path, revision: str, site: Site) -> bytes | None:
    if Path(site.path).is_absolute() or ".." in Path(site.path).parts:
        return None
    try:
        source = _source(root, revision, site.path)
    except (ValueError, UnicodeError):
        return None
    if site.line is None:
        return hashlib.sha256(source).digest()
    lines = source.splitlines()
    if site.line > len(lines):
        return None
    content = lines[site.line - 1]
    return content if content.strip() and lines.count(content) == 1 else None


def _same_site(root: Path, base: str, candidate: str, before: Site, after: Site) -> bool:
    start = _anchor(root, base, before)
    return (
        start is not None
        and (before.line is None) == (after.line is None)
        and start == _anchor(root, candidate, after)
    )


def _witnesses(frame: Object, keys: Collection[WindowKey]) -> dict[WindowKey, Witness]:
    occurrences = Counter(
        text(obj(row)["id"]) for rows in obj(frame["windows"]).values() for row in array(rows)
    )
    holds = obj(obj(frame.get("explain", {})).get("holds", {}))
    dispatches = {}
    for item in array(holds.get("gaps", [])):
        row = obj(item)
        if "rust_dispatch" in row:
            dispatches[text(row["id"])] = obj(row["rust_dispatch"])
    found = {}
    for key in keys:
        hold = dispatches.get(key[1], {})
        if (
            occurrences[key[1]] == 1
            and "caller" in hold
            and "implementation" in hold
            and "detail" not in hold
        ):
            dispatch = Dispatch(
                *(text(hold[field]) for field in ("source", "target", "cause", "configuration"))
            )
            found[key] = Witness(dispatch, _site(hold["caller"]), _site(hold["implementation"]))
    return found


def proven_moves(
    root: Path,
    base: str,
    candidate: str,
    before: Object,
    after: Object,
    removed: Collection[WindowKey],
    added: Collection[WindowKey],
) -> list[tuple[WindowKey, WindowKey, MoveEvidence]]:
    if not removed or not added:
        return []
    old, fresh = _witnesses(before, removed), _witnesses(after, added)
    if not old or not fresh:
        return []
    renames = (
        git_bytes(
            root,
            "diff",
            "--name-status",
            "-z",
            "--find-renames=100%",
            "--diff-filter=R",
            base,
            candidate,
        )
        .decode(errors="surrogateescape")
        .split("\0")
    )
    renamed = dict(zip(renames[1::3], renames[2::3], strict=True))
    by_site: dict[tuple[str, Dispatch, str, str], list[WindowKey]] = defaultdict(list)
    for key, site in fresh.items():
        by_site[key[0], site.dispatch, site.caller.path, site.target.path].append(key)
    pairs: dict[WindowKey, list[WindowKey]] = defaultdict(list)
    for key, prior in old.items():
        for other in by_site[
            key[0],
            prior.dispatch,
            renamed.get(prior.caller.path, prior.caller.path),
            renamed.get(prior.target.path, prior.target.path),
        ]:
            current = fresh[other]
            if all(
                _same_site(root, base, candidate, start, end)
                for start, end in ((prior.caller, current.caller), (prior.target, current.target))
            ):
                pairs[other].append(key)
    counts = Counter(key for matches in pairs.values() for key in matches)
    result = []
    for other, matches in sorted(pairs.items()):
        if len(matches) != 1 or counts[matches[0]] != 1:
            continue
        key = matches[0]
        prior, current = old[key], fresh[other]
        result.append(
            (
                key,
                other,
                MoveEvidence(
                    prior.dispatch,
                    current.dispatch,
                    prior.caller,
                    current.caller,
                    prior.target,
                    current.target,
                ),
            )
        )
    return result
